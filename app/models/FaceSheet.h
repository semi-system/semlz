#pragma once

#include "CoreClient.h"

#include <QImage>
#include <QMutex>
#include <QPointer>
#include <QtQmlIntegration/qqmlintegration.h>

class QJSEngine;
class QQmlEngine;

// The faces that the official clients draw, all in one picture that the service offers. It is fetched and never part of the
// application. Without it, the fonts of the system draw what they can.
class FaceSheet : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
    Q_PROPERTY(bool ready READ ready NOTIFY changed)
    // Those of the service itself, by the signs that stand for them.
    Q_PROPERTY(QStringList signs READ signs CONSTANT)

public:
    // There is one, and it exists before QML asks for it.
    static FaceSheet &instance();
    static FaceSheet *create(QQmlEngine *, QJSEngine *);

    // Has it fetched for this account, unless it is there.
    void fetch(CoreClient *core, const QString &account);
    // Whether the bytes were such a sheet.
    bool take(const QByteArray &png);
    void forget();

    bool ready() const { return m_ready; }
    static QStringList signs();
    // For an Image, by the signs or the face itself. Empty if it is not on the sheet, or the sheet is not there.
    Q_INVOKABLE QString sourceOf(const QString &face) const;
    // Whether a font of this system has it.
    Q_INVOKABLE static bool canDraw(const QString &face);
    // Whether one begins at this place of the text, and how many letters it has. 0 if none does.
    static qsizetype lengthAt(const QString &text, qsizetype start);
    // The picture that `sourceOf` has named. From any thread.
    QImage cut(const QString &place, const QSize &size) const;

signals:
    void changed();

private:
    FaceSheet() = default;

    QPointer<CoreClient> m_core;
    quint64 m_request = 0;
    bool m_ready = false;
    mutable QMutex m_lock;
    QImage m_sheet; // guarded by m_lock
};
