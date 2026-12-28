#include "FaceSheet.h"

#include "Faces.h"

#include <QFile>
#include <QGuiApplication>
#include <QHash>
#include <QMutexLocker>
#include <QQmlEngine>
#include <QTextLayout>

#include <algorithm>

using namespace Qt::StringLiterals;

namespace {

// The names of both have the sum of what is in them, so this one never changes.
constexpr auto SHEET = "https://chat.zalo.me/assets/emoji.1e7786c93c8a0c1773f165e2de2fd129.png"_L1;
constexpr auto SUM = "39e30cb3dda96560788ff4af83bdfa48d0d550dd307b017e5bb435c1eb72c6dc"_L1;
constexpr QSize CELLS(51, 41);
constexpr int SIDE = 64;
constexpr QChar AS_PICTURE(0xfe0f);

struct Table
{
    Table()
    {
        QFile file(u":/faces/faces.txt"_s);
        if (!file.open(QFile::ReadOnly))
            return;
        const QStringList columns = QString::fromUtf8(file.readAll()).split(u'\n');
        for (int column = 0; column < columns.size(); ++column) {
            const QStringList faces = columns[column].split(u' ', Qt::SkipEmptyParts);
            for (int row = 0; row < faces.size(); ++row) {
                if (faces[row] == u"-")
                    continue;
                places.insert(plain(faces[row]), QPoint(column, row));
                longest = std::max(longest, faces[row].size());
            }
        }
        places.insert(u";8"_s, places.value(u":q"_s));
    }
    // Some are written with a mark that asks for a picture, and some without it.
    static QString plain(QString face) { return face.remove(AS_PICTURE); }

    QHash<QString, QPoint> places;
    qsizetype longest = 0;
};

const Table &table()
{
    static const Table table;
    return table;
}

} // namespace

FaceSheet::FaceSheet(const QString &address, const QString &sum) : m_address(address), m_sum(sum) {}

FaceSheet &FaceSheet::instance()
{
    static FaceSheet sheet(SHEET, SUM);
    return sheet;
}

FaceSheet *FaceSheet::create(QQmlEngine *, QJSEngine *)
{
    QQmlEngine::setObjectOwnership(&instance(), QQmlEngine::CppOwnership);
    return &instance();
}

void FaceSheet::follow(CoreClient *core, const AccountController *accounts)
{
    m_core = core;
    connect(core, &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (!m_request || request != m_request)
            return;
        m_request = 0;
        if (!errorCode)
            take(m_core->takeBytes(request));
    });
    // At a start, accounts are known long before anything can be fetched with them.
    const auto look = [this, accounts] {
        const QString connected = accounts->status() == AccountController::Online ? accounts->current() : QString();
        if (connected == m_connected)
            return;
        m_connected = connected;
        if (!m_ready && !m_request && !connected.isEmpty())
            m_request = m_core->loadExactly(connected, m_address, m_sum);
    };
    connect(accounts, &AccountController::currentChanged, this, look);
    connect(accounts, &AccountController::changed, this, look);
    look();
}

bool FaceSheet::take(const QByteArray &png)
{
    QImage sheet = QImage::fromData(png, "PNG");
    if (sheet.size() != CELLS * SIDE)
        return false;
    {
        const QMutexLocker locker(&m_lock);
        m_sheet = std::move(sheet);
    }
    m_ready = true;
    emit changed();
    return true;
}

void FaceSheet::forget()
{
    {
        const QMutexLocker locker(&m_lock);
        m_sheet = {};
    }
    m_ready = false;
    emit changed();
}

QStringList FaceSheet::signs()
{
    return faceCodes();
}

QString FaceSheet::sourceOf(const QString &face) const
{
    if (!m_ready)
        return {};
    const auto place = table().places.constFind(Table::plain(face).toLower());
    return place == table().places.constEnd() ? QString() : u"image://media/faces/%1-%2"_s.arg(place->x()).arg(place->y());
}

bool FaceSheet::canDraw(const QString &face)
{
    QTextLayout layout(face, QGuiApplication::font());
    layout.beginLayout();
    layout.createLine();
    layout.endLayout();
    const QList<QGlyphRun> runs = layout.glyphRuns();
    return !runs.isEmpty() && std::ranges::none_of(runs, [](const QGlyphRun &run) { return run.glyphIndexes().contains(0u); });
}

qsizetype FaceSheet::lengthAt(const QString &text, qsizetype start)
{
    // Letters and digits begin none, or a 1 in a text would have to be compared with all of them.
    // Signs such as ™ or an arrow are pictures only where that is asked for.
    if (text[start].unicode() < 0xa9 || (text[start].unicode() < 0x231a && text.sliced(start + 1, std::min<qsizetype>(1, text.size() - start - 1)) != AS_PICTURE))
        return 0;
    constexpr QChar joint(0x200d);
    if (start && text[start - 1] == joint)
        return 0;
    // One of the colours of skin.
    const auto isColour = [&](qsizetype at) {
        return at + 1 < text.size() && text[at] == QChar(0xd83c) && text[at + 1] >= QChar(0xdffb) && text[at + 1] <= QChar(0xdfff);
    };
    for (qsizetype length = std::min(table().longest + 2, text.size() - start); length > 0; --length) {
        // Not in the middle of what belongs together.
        const qsizetype end = start + length;
        if (end < text.size() && (text[end].isLowSurrogate() || text[end] == AS_PICTURE || text[end] == joint || isColour(end)))
            continue;
        if (table().places.contains(Table::plain(text.sliced(start, length))))
            return length;
    }
    return 0;
}

QImage FaceSheet::cut(const QString &place, const QSize &size) const
{
    const int column = place.section(u'-', 0, 0).toInt(), row = place.section(u'-', 1).toInt();
    if (column < 0 || row < 0 || column >= CELLS.width() || row >= CELLS.height())
        return {};
    QImage face;
    {
        const QMutexLocker locker(&m_lock);
        // Without a sheet, a copy would be empty, but not null.
        if (!m_sheet.isNull())
            face = m_sheet.copy(column * SIDE, row * SIDE, SIDE, SIDE);
    }
    if (face.isNull())
        return {};
    face = face.convertToFormat(QImage::Format_ARGB32_Premultiplied);
    return size.isEmpty() ? face : face.scaled(size, Qt::KeepAspectRatio, Qt::SmoothTransformation);
}
