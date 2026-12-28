#include "Steps.h"

#include <QCoreApplication>
#include <QMouseEvent>
#include <QQuickItem>
#include <QQuickWindow>
#include <QRegularExpression>

#include <algorithm>

using namespace Qt::StringLiterals;

static constexpr int MostSteps = 24;

Steps::Steps(const QString &file, QObject *parent) : QObject(parent), m_file(file)
{
    m_time.start();
    // Without a file, nothing is noted.
    if (m_file.open(QFile::WriteOnly | QFile::Truncate))
        qApp->installEventFilter(this);
}

void Steps::add(const QString &step)
{
    if (!m_file.isOpen())
        return;
    m_steps.append(u"  %1 s  %2\n"_s.arg(double(m_time.elapsed()) / 1000, 0, 'f', 1).arg(step));
    if (m_steps.size() > MostSteps)
        m_steps.removeFirst();
    const QByteArray all = m_steps.join(QString()).toUtf8();
    m_file.seek(0);
    m_file.write(all);
    m_file.resize(all.size());
    m_file.flush();
}

QString Steps::plain(const QString &objectName)
{
    static const QRegularExpression form(u"^[A-Za-z]+(?:-[a-z]+)?(?![^ -])"_s);
    return form.match(objectName).captured();
}

// The innermost thing with a name, the one on top first. Many things lie over others without being seen.
static QString nameAt(const QQuickItem *item, QPointF at)
{
    QList<QQuickItem *> children = item->childItems();
    std::ranges::stable_sort(children, {}, &QQuickItem::z);
    for (auto child = children.crbegin(); child != children.crend(); ++child) {
        const QPointF inside = item->mapToItem(*child, at);
        if (!(*child)->isVisible() || ((*child)->clip() && !(*child)->contains(inside)))
            continue;
        if (const QString name = nameAt(*child, inside); !name.isEmpty())
            return name;
    }
    return item->contains(at) ? Steps::plain(item->objectName()) : QString();
}

bool Steps::eventFilter(QObject *watched, QEvent *event)
{
    // This sees every event there is, so it has to be quick about most of them.
    if (event->type() == QEvent::MouseButtonPress || event->type() == QEvent::KeyPress) {
        if (auto *window = qobject_cast<QQuickWindow *>(watched)) {
            if (event->type() == QEvent::KeyPress) {
                const int key = static_cast<QKeyEvent *>(event)->key();
                if (key == Qt::Key_Escape || key == Qt::Key_Return || key == Qt::Key_Enter)
                    add(key == Qt::Key_Escape ? u"Escape"_s : u"Enter"_s);
            } else {
                const auto *mouse = static_cast<QMouseEvent *>(event);
                const QString name = nameAt(window->contentItem(), mouse->position());
                add((mouse->button() == Qt::RightButton ? u"right click on "_s : u"click on "_s) + (name.isEmpty() ? u"nothing with a name"_s : name));
            }
        }
    }
    return QObject::eventFilter(watched, event);
}
