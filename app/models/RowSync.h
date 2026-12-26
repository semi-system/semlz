#pragma once

#include <QtGlobal>

#include <QList>
#include <QSet>

// Turns `current` into `next` with the smallest row signals that keep a view's scroll
// position: removals, moves, insertions and per-row updates, never a reset.
// `view` receives them as calls: see RowModel::Signals.
template<typename Row, typename Key, typename Signals>
void syncRows(QList<Row> &current, const QList<Row> &next, Key keyOf, Signals &&view)
{
    using KeyType = std::decay_t<decltype(keyOf(next.first()))>;
    QSet<KeyType> wanted;
    wanted.reserve(next.size());
    for (const Row &row : next)
        wanted.insert(keyOf(row));

    for (qsizetype last = current.size() - 1; last >= 0;) {
        if (wanted.contains(keyOf(current[last]))) {
            --last;
            continue;
        }
        qsizetype first = last;
        while (first > 0 && !wanted.contains(keyOf(current[first - 1])))
            --first;
        view.beginRemove(first, last);
        current.remove(first, last - first + 1);
        view.endRemove();
        last = first - 1;
    }

    QSet<KeyType> present;
    present.reserve(current.size());
    for (const Row &row : std::as_const(current))
        present.insert(keyOf(row));

    for (qsizetype i = 0; i < next.size(); ++i) {
        const KeyType key = keyOf(next[i]);
        if (i < current.size() && keyOf(current[i]) == key) {
            if (!(current[i] == next[i])) {
                current[i] = next[i];
                view.changed(i);
            }
        } else if (present.contains(key)) {
            qsizetype from = i + 1;
            while (from < current.size() && keyOf(current[from]) != key)
                ++from;
            if (from == current.size())
                continue; // A repeated key: the engine never sends one, so ignore it.
            view.beginMove(from, i);
            current.move(from, i);
            view.endMove();
            if (!(current[i] == next[i])) {
                current[i] = next[i];
                view.changed(i);
            }
        } else {
            qsizetype last = i;
            while (last + 1 < next.size() && !present.contains(keyOf(next[last + 1])))
                ++last;
            view.beginInsert(i, last);
            for (qsizetype n = i; n <= last; ++n)
                current.insert(n, next[n]);
            view.endInsert();
            i = last;
        }
    }
}
