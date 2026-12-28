#pragma once

#include <QElapsedTimer>
#include <QFile>
#include <QObject>
#include <QStringList>

// The last things that were done in the interface, for the notes about a crash: which buttons were pressed, by the names that
// they have in our code, and never what stood on them or what was typed. Written down at once, because some crashes leave no
// time for it.
class Steps : public QObject
{
    Q_OBJECT

public:
    explicit Steps(const QString &file, QObject *parent = nullptr);

    void add(const QString &step);
    // The part of a name that is the same for everybody. The rest can be the id of a person.
    static QString plain(const QString &objectName);

    bool eventFilter(QObject *watched, QEvent *event) override;

private:
    QFile m_file;
    QElapsedTimer m_time;
    QStringList m_steps;
};
