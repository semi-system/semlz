#pragma once

#include "Language.h"
#include "RowSync.h"

#include <QAbstractListModel>
#include <QtQmlIntegration/qqmlintegration.h>

// Base of the read-only lists. Not a template, because QML has to know every base class.
class RowModel : public QAbstractListModel
{
    Q_OBJECT
    QML_ANONYMOUS

protected:
    explicit RowModel(QObject *parent) : QAbstractListModel(parent)
    {
        connect(&Language::instance(), &Language::changed, this, [this] {
            if (rowCount() > 0)
                emit dataChanged(index(0), index(rowCount() - 1));
        });
    }

    template<typename Row, typename Key>
    void replaceRows(QList<Row> &rows, const QList<Row> &next, Key keyOf)
    {
        syncRows(rows, next, keyOf, Signals{*this});
    }

    template<typename Row>
    void clearRows(QList<Row> &rows)
    {
        if (rows.isEmpty())
            return;
        beginResetModel();
        rows.clear();
        endResetModel();
    }

    template<typename Row>
    const Row *rowAt(const QList<Row> &rows, const QModelIndex &index) const
    {
        const bool valid = checkIndex(index, CheckIndexOption::IndexIsValid
                                                 | CheckIndexOption::ParentIsInvalid);
        return valid ? &rows[index.row()] : nullptr;
    }

private:
    struct Signals
    {
        RowModel &model;
        void beginRemove(qsizetype first, qsizetype last) { model.beginRemoveRows({}, int(first), int(last)); }
        void endRemove() { model.endRemoveRows(); }
        void beginInsert(qsizetype first, qsizetype last) { model.beginInsertRows({}, int(first), int(last)); }
        void endInsert() { model.endInsertRows(); }
        void beginMove(qsizetype from, qsizetype to) { model.beginMoveRows({}, int(from), int(from), {}, int(to)); }
        void endMove() { model.endMoveRows(); }
        void changed(qsizetype row)
        {
            const QModelIndex index = model.index(int(row));
            emit model.dataChanged(index, index);
        }
    };
};
