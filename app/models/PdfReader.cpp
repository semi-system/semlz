#include "PdfReader.h"

#include "Preferences.h"

#include <QFileInfo>
#include <QSaveFile>

using namespace Qt::StringLiterals;

PdfReader::PdfReader(QObject *parent)
    : QObject(parent)
{
    connect(this, &PdfReader::sourceChanged, this, &PdfReader::load);
    connect(&m_pages, &PdfPages::stateChanged, this, [this] {
        if (std::exchange(m_missing, 0))
            emit savingChanged();
        emit changed();
    });
    connect(&m_pages, &PdfPages::read, this, [this](int page, const QList<PictureWord> &words) {
        if (!m_missing || !m_texts.value(page).isNull())
            return;
        QString text = u""_s;
        for (qsizetype n = 0; n < words.size(); ++n) {
            if (n > 0)
                text += words[n].line == words[n - 1].line ? u' ' : u'\n';
            text += words[n].text;
        }
        m_texts[page] = text;
        if (--m_missing == 0) {
            emit savingChanged();
            writeText();
        }
    });
}

PdfReader::~PdfReader()
{
    if (m_messages && m_messages->core() && m_request)
        m_messages->core()->cancel(m_request);
}

QString PdfReader::trouble() const
{
    if (m_failed)
        return u"pdf.notFetched"_s;
    switch (m_pages.state()) {
    case PdfPages::Unreadable:
        return u"pdf.unreadable"_s;
    case PdfPages::Locked:
        return u"pdf.locked"_s;
    case PdfPages::Unsafe:
        return u"pdf.unsafe"_s;
    default:
        return {};
    }
}

void PdfReader::load()
{
    if (!m_messages || !m_messages->core() || m_url.isEmpty() || m_name.isEmpty() || m_request || !m_folder.isValid())
        return;
    CoreClient *core = m_messages->core();
    connect(core, &CoreClient::commandDone, this, [this, core](quint64 request, int errorCode) {
        if (request != m_request)
            return;
        m_request = 0;
        QFile file(core->takePath(request));
        m_failed = errorCode || !file.open(QFile::ReadOnly);
        if (!m_failed)
            m_pages.open(file.readAll());
        // It is only needed in memory.
        file.remove();
        emit changed();
    });
    m_request = core->saveFile(m_messages->account(), m_url, m_folder.path(), u"document.pdf"_s);
    emit changed();
}

void PdfReader::saveText()
{
    if (m_missing || !count())
        return;
    m_texts = QStringList(count());
    m_missing = count();
    emit savingChanged();
    for (int page = 0; page < count() && m_missing; ++page)
        m_pages.readWords(page);
}

void PdfReader::writeText()
{
    const QString text = m_texts.join(u"\n\n"_s).trimmed();
    m_texts.clear();
    if (text.isEmpty())
        return emit textFailed(u"pdf.noText"_s);
    const QString base = Preferences::instance().folder("downloads") + u'/' + QFileInfo(m_name).completeBaseName();
    QString path = base + u".txt"_s;
    for (int n = 2; QFileInfo::exists(path); ++n)
        path = base + u" (%1).txt"_s.arg(n);
    QSaveFile file(path);
    if (!file.open(QFile::WriteOnly) || file.write(text.toUtf8() + '\n') < 0 || !file.commit())
        return emit textFailed(u"pdf.textFailed"_s);
    emit textSaved(path);
}
