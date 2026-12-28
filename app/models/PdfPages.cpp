#include "PdfPages.h"

#include <QCoreApplication>
#include <QFileInfo>
#include <QProcessEnvironment>
#include <QtEndian>

using namespace Qt::StringLiterals;

namespace {

// As in crates/im-pdf.
constexpr int MostPages = 5000;
constexpr int Widest = 4000;
constexpr qint64 MostPoints = 40'000'000;
constexpr qsizetype LargestFile = 200 << 20;
constexpr int MostWords = 200'000;
constexpr int LongestWord = 100'000;

template<typename T>
T numberAt(const QByteArray &bytes, qsizetype place)
{
    return qFromLittleEndian<T>(bytes.constData() + place);
}

QString reader()
{
#ifdef Q_OS_WIN
    const QString name = u"" APP_ID "-pdf.exe"_s;
#else
    const QString name = u"" APP_ID "-pdf"_s;
#endif
    const QString here = QCoreApplication::applicationDirPath();
    // In packages it has a folder of its own. Where it was built, and on macOS, it is beside the application.
    const QString packed = here + u"/pdf/"_s + name;
    return QFileInfo::exists(packed) ? packed : here + u'/' + name;
}

} // namespace

PdfPages::PdfPages(QObject *parent)
    : QObject(parent)
{
    // A document can be made to take for ever.
    m_patience.setSingleShot(true);
    m_patience.setInterval(20'000);
    connect(&m_patience, &QTimer::timeout, this, [this] { end(Unreadable); });
}

PdfPages::~PdfPages()
{
    end(Closed);
    // Those that were ended just now. They are gone at once, and nobody may be left behind.
    for (QProcess *reader : findChildren<QProcess *>())
        reader->waitForFinished(1000);
}

double PdfPages::shape(int page) const
{
    const QSizeF size = m_sizes.value(page);
    return size.width() > 0 ? size.height() / size.width() : 0;
}

void PdfPages::become(State state)
{
    if (state == m_state)
        return;
    m_state = state;
    emit stateChanged();
}

void PdfPages::end(State state)
{
    m_patience.stop();
    if (QProcess *reader = std::exchange(m_reader, nullptr)) {
        reader->disconnect(this);
        if (reader->state() == QProcess::NotRunning) {
            reader->deleteLater();
        } else {
            connect(reader, &QProcess::finished, reader, &QObject::deleteLater);
            reader->kill();
        }
    }
    m_heard.clear();
    m_wishes.clear();
    m_words.clear();
    m_asked = {};
    m_sizes.clear();
    become(state);
}

void PdfPages::close()
{
    end(Closed);
}

void PdfPages::open(const QByteArray &document)
{
    end(Closed);
    if (document.isEmpty() || document.size() > LargestFile)
        return become(Unreadable);
    m_reader = new QProcess(this);
    // It learns nothing from us but the document.
    QProcessEnvironment environment;
#ifdef Q_OS_WIN
    environment.insert(u"SystemRoot"_s, qEnvironmentVariable("SystemRoot"));
#else
    environment.insert(u"LANG"_s, u"C"_s); // An empty one would be ours.
#endif
    m_reader->setProcessEnvironment(environment);
    m_reader->setProgram(reader());
    m_reader->setStandardErrorFile(QProcess::nullDevice());
    connect(m_reader, &QProcess::readyReadStandardOutput, this, &PdfPages::hear);
    connect(m_reader, &QProcess::finished, this, [this] {
        hear();
        if (m_reader)
            end(Unreadable);
    });
    connect(m_reader, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart)
            end(Unreadable);
    });
    become(Reading);
    m_patience.start();
    m_reader->start();
    const qint32 size = qToLittleEndian(qint32(document.size()));
    m_reader->write(reinterpret_cast<const char *>(&size), sizeof size);
    m_reader->write(document);
}

void PdfPages::hear()
{
    if (!m_reader)
        return;
    m_heard += m_reader->readAllStandardOutput();
    while (m_reader && !m_heard.isEmpty()) {
        const bool used = m_state == Reading   ? hearSizes()
            : m_asked.what == Picture ? hearPicture()
            : m_asked.what == Words   ? hearWords()
                                      : (end(Unreadable), false); // Nobody has asked for that.
        if (!used)
            return;
        next();
    }
}

bool PdfPages::hearSizes()
{
    if (m_heard.size() < 4)
        return false;
    const qint32 count = numberAt<qint32>(m_heard, 0);
    if (count < 1 || count > MostPages) {
        end(count == -2 ? Locked : count == -3 ? Unsafe : Unreadable);
        return false;
    }
    if (m_heard.size() < 4 + qsizetype(count) * 8)
        return false;
    for (int page = 0; page < count; ++page) {
        const float width = numberAt<float>(m_heard, 4 + page * 8), height = numberAt<float>(m_heard, 8 + page * 8);
        const bool sound = width >= 1 && height >= 1 && width < 1e6f && height < 1e6f && height / width < 50 && width / height < 50;
        m_sizes.append(sound ? QSizeF(width, height) : QSizeF());
    }
    m_heard.remove(0, 4 + qsizetype(count) * 8);
    m_patience.stop();
    become(Ready);
    return true;
}

bool PdfPages::hearPicture()
{
    if (m_heard.size() < 16)
        return false;
    const qint32 what = numberAt<qint32>(m_heard, 0), page = numberAt<qint32>(m_heard, 4);
    const qint32 width = numberAt<qint32>(m_heard, 8), height = numberAt<qint32>(m_heard, 12);
    const bool none = width == 0 && height == 0;
    const bool sound = none || (width == m_asked.width && height >= 1 && qint64(width) * height <= MostPoints);
    if (what != Picture || page != m_asked.page || !sound) {
        end(Unreadable);
        return false;
    }
    const qsizetype bytes = qsizetype(width) * height * 4;
    if (m_heard.size() < 16 + bytes)
        return false;
    QImage picture;
    if (!none)
        picture = QImage(reinterpret_cast<const uchar *>(m_heard.constData()) + 16, width, height, width * 4, QImage::Format_RGB32).copy();
    m_heard.remove(0, 16 + bytes);
    m_asked = {};
    emit drawn(page, picture);
    return true;
}

bool PdfPages::hearWords()
{
    if (m_heard.size() < 12)
        return false;
    const qint32 what = numberAt<qint32>(m_heard, 0), page = numberAt<qint32>(m_heard, 4), count = numberAt<qint32>(m_heard, 8);
    if (what != Words || page != m_asked.page || count < 0 || count > MostWords) {
        end(Unreadable);
        return false;
    }
    QList<PictureWord> words;
    qsizetype at = 12;
    for (int n = 0; n < count; ++n) {
        if (m_heard.size() < at + 24)
            return false;
        const qint32 length = numberAt<qint32>(m_heard, at + 20);
        if (length < 0 || length > LongestWord) {
            end(Unreadable);
            return false;
        }
        if (m_heard.size() < at + 24 + length)
            return false;
        const auto part = [&](int place) { return qBound(0.0, double(numberAt<float>(m_heard, at + place)), 1.0); };
        words.append({.text = QString::fromUtf8(m_heard.constData() + at + 24, length),
                      .line = int(numberAt<quint32>(m_heard, at) & 0x7fffffff),
                      .place = QRectF(part(4), part(8), part(12), part(16))});
        at += 24 + length;
    }
    m_heard.remove(0, at);
    m_asked = {};
    m_words.insert(page, words);
    emit read(page, words);
    return true;
}

void PdfPages::draw(int page, int width)
{
    if (page < 0 || page >= count() || width < 1)
        return;
    forget(page);
    m_wishes.append({Picture, page, qMin(width, Widest)});
    next();
}

void PdfPages::forget(int page)
{
    m_wishes.removeIf([page](const Wish &wish) { return wish.what == Picture && wish.page == page; });
}

void PdfPages::readWords(int page)
{
    if (page < 0 || page >= count())
        return;
    if (const auto known = m_words.constFind(page); known != m_words.constEnd())
        return emit read(page, *known);
    const bool wanted = std::ranges::any_of(m_wishes, [page](const Wish &wish) { return wish.what == Words && wish.page == page; });
    // Behind all pictures, because those are waited for.
    if (!wanted && !(m_asked.what == Words && m_asked.page == page))
        m_wishes.prepend({Words, page, 0});
    next();
}

void PdfPages::next()
{
    if (m_state != Ready || !m_reader || m_asked.what != Nothing)
        return;
    if (m_wishes.isEmpty())
        return m_patience.stop();
    // Whoever turns the pages quickly wants the last one.
    m_asked = m_wishes.takeLast();
    const qint32 numbers[] = {qToLittleEndian(m_asked.what), qToLittleEndian(m_asked.page), qToLittleEndian(m_asked.width)};
    m_reader->write(reinterpret_cast<const char *>(numbers), sizeof numbers);
    m_patience.start();
}
