#pragma once

#include <QString>

// What speaks against opening an address that somebody has sent. It is looked for on this computer, and nobody is asked.
enum class LinkDoubt {
    None,
    Disguised, // a name before the server's makes it look like another one
    Letters,   // the server's name has letters that look like others
    Numbers,   // the server has no name at all
    Program,   // leads to a program
};

LinkDoubt doubtAbout(const QString &url);
// Of the server that the address really leads to.
QString serverOf(const QString &url);
