#pragma once

#include <QtGlobal>

#include <QList>
#include <QSet>

// Turns `current` into `next` with the smallest row signals that keep a view's scroll
// position: removals, moves, insertions and per-row updates, never a reset. A key that `next`
// repeats counts once, at its first place.
// `view` receives them as calls: see RowModel::Signals.
template<typename Row, typename Key, typename Signals>
void syncRows(QList<Row> &current, QList<Row> next, Key keyOf, Signals &&view)
{
    using KeyType = std::decay_t<decltype(keyOf(next.first()))>;
    QSet<KeyType> wanted;
    wanted.reserve(next.size());
    next.removeIf([&](const Row &row) {
        const auto before = wanted.size();
        wanted.insert(keyOf(row));
        return wanted.size() == before;
    });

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
            while (keyOf(current[from]) != key)
                ++from;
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
