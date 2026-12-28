#include "BankNumbers.h"

#include <QHash>
#include <QRegularExpression>

#include <algorithm>

using namespace Qt::StringLiterals;

namespace {

struct Bank
{
    const char16_t *bin;
    const char16_t *name;
    const char16_t *sure;   // nobody means anything else by these
    const char16_t *unsure; // only right beside a number, or together with a word for an account
};

// The numbers are those that NAPAS has given out. Names in plain letters, with commas between them.
constexpr Bank BANKS[] = {
    {u"970436", u"Vietcombank", u"vietcombank,vietcom bank,viet com bank,vietcom,vcb", u"ngoai thuong"},
    {u"970415", u"VietinBank", u"vietinbank,vietin bank,vietin,viettinbank,viettin bank,ctg", u"cong thuong"},
    {u"970418", u"BIDV", u"bidv", u"dau tu va phat trien"},
    {u"970405", u"Agribank", u"agribank,agri bank,vbard", u"nong nghiep,agri"},
    {u"970407", u"Techcombank", u"techcombank,techcom bank,techcom,tcb", u"ky thuong,tech"},
    {u"970422", u"MB Bank", u"mbbank,mb bank,mbb", u"mb,quan doi"},
    {u"970416", u"ACB", u"acb", u"a chau"},
    {u"970432", u"VPBank", u"vpbank,vp bank", u"vp,vpb"},
    {u"970423", u"TPBank", u"tpbank,tp bank,tien phong bank", u"tpb,tien phong"},
    {u"970403", u"Sacombank", u"sacombank,sacom bank,sacom", u"stb"},
    {u"970437", u"HDBank", u"hdbank,hd bank", u"hdb"},
    {u"970441", u"VIB", u"vib", u"quoc te"},
    {u"970443", u"SHB", u"shb", u""},
    {u"970426", u"MSB", u"msb,maritime bank", u"hang hai"},
    {u"970440", u"SeABank", u"seabank,sea bank", u"dong nam a"},
    {u"970448", u"OCB", u"ocb", u"phuong dong"},
    {u"970431", u"Eximbank", u"eximbank,exim bank", u"exim"},
    {u"970449", u"LPBank", u"lpbank,lp bank,lienvietpostbank,lien viet post bank,lienvietbank,lpb", u"lien viet"},
    {u"970429", u"SCB", u"scb", u""},
    {u"970412", u"PVcomBank", u"pvcombank,pvcom bank,pv com bank", u"pvcom"},
    {u"970409", u"Bac A Bank", u"bac a bank,bacabank", u"bac a"},
    {u"970425", u"ABBANK", u"abbank,ab bank", u"an binh"},
    {u"970427", u"VietABank", u"vietabank,viet a bank", u"viet a"},
    {u"970428", u"Nam A Bank", u"nam a bank,namabank", u"nam a"},
    {u"970419", u"NCB", u"ncb", u"quoc dan"},
    {u"970454", u"BVBank", u"bvbank,viet capital bank,ban viet bank", u"ban viet"},
    {u"970452", u"KienlongBank", u"kienlongbank,kien long bank", u"kien long"},
    {u"970438", u"BAOVIET Bank", u"baovietbank,bao viet bank,baoviet bank", u""},
    {u"970400", u"SAIGONBANK", u"saigonbank,saigon bank,sai gon bank", u""},
    {u"970446", u"Co-opBank", u"coopbank,co op bank,coop bank", u""},
    {u"970433", u"VietBank", u"vietbank,viet bank", u""},
    {u"970430", u"PGBank", u"pgbank,pg bank", u""},
    {u"970408", u"GPBank", u"gpbank,gp bank", u""},
    {u"970421", u"VRB", u"vrb", u""},
    {u"970406", u"Vikki Bank", u"dongabank,dong a bank,vikkibank,vikki bank", u"dong a"},
    {u"970414", u"MBV", u"oceanbank,ocean bank,mbv", u""},
    {u"970444", u"VCBNeo", u"cbbank,cb bank,vcbneo,vcb neo", u""},
    {u"970424", u"Shinhan Bank", u"shinhanbank,shinhan bank,shinhan", u""},
    {u"970457", u"Woori Bank", u"wooribank,woori bank,woori", u""},
    {u"970458", u"UOB", u"uob", u""},
    {u"970439", u"Public Bank", u"public bank,publicbank", u""},
    {u"970410", u"Standard Chartered", u"standard chartered", u""},
    {u"458761", u"HSBC", u"hsbc", u""},
    {u"422589", u"CIMB", u"cimb", u""},
    {u"970434", u"Indovina Bank", u"indovinabank,indovina bank,indovina", u""},
    {u"970442", u"Hong Leong Bank", u"hong leong bank,hong leong", u""},
    {u"546034", u"CAKE", u"cake by vpbank,vpbank cake", u"cake"},
    {u"546035", u"Ubank", u"ubank,ubank by vpbank,vpbank ubank", u""},
    {u"963388", u"Timo", u"timo", u""},
};
constexpr const char16_t *ACCOUNT = u"stk,so tk,tk,so tai khoan,tai khoan,account number,account no,bank account,ngan hang";
// A number after one of these is something else, even if a bank is named beside it.
constexpr const char16_t *OTHER = u"sdt,so dt,dt,so dien thoai,dien thoai,dien thoai lien he,phone,tel,mobile,hotline,call,goi,lien he,lh,zalo,momo,"
                                  "zalopay,viettelpay,cccd,cmnd,cmt,can cuoc,can cuoc cong dan,ho chieu,otp,ma,ma otp,ma so,ma so thue,mst,ma don,"
                                  "ma don hang,ma gd,ma giao dich,ma van don,ma ve,id,imei,serial,pass,password,mat khau,so tien,gia,tong,tong cong,"
                                  "con lai,so du,bien so,so the";

struct Meaning
{
    enum Kind { SureBank, UnsureBank, Account, Other } kind = Other;
    QString bin;
};

// A word or a few that say something about a number beside them.
struct Term
{
    qsizetype start, end; // in the plain text, as below
    Meaning meaning;
    bool isBank() const { return meaning.kind == Meaning::SureBank || meaning.kind == Meaning::UnsureBank; }
};

constexpr int LONGEST_TERM = 4; // words

const QHash<QString, Meaning> &meanings()
{
    static const QHash<QString, Meaning> known = [] {
        QHash<QString, Meaning> known;
        const auto add = [&](const char16_t *words, const Meaning &meaning) {
            for (const QString &word : QString::fromUtf16(words).split(u',', Qt::SkipEmptyParts))
                known.insert(word, meaning);
        };
        add(OTHER, {Meaning::Other, {}});
        add(ACCOUNT, {Meaning::Account, {}});
        for (const Bank &bank : BANKS) {
            add(bank.unsure, {Meaning::UnsureBank, QString::fromUtf16(bank.bin)});
            add(bank.sure, {Meaning::SureBank, QString::fromUtf16(bank.bin)});
        }
        return known;
    }();
    return known;
}

// In small letters without marks, and for each of its letters the place in the text it was made from.
struct Plain
{
    explicit Plain(const QString &text)
    {
        letters.reserve(text.size());
        places.reserve(text.size() + 1);
        for (qsizetype at = 0; at < text.size(); ++at) {
            QChar letter = text[at];
            if (letter.isMark())
                continue;
            if (letter.isLetter()) {
                letter = letter.toLower();
                for (QString parts = letter.decomposition(); !parts.isEmpty(); parts = letter.decomposition())
                    letter = parts[0];
                if (letter == u'đ')
                    letter = u'd';
            }
            letters.append(letter);
            places.append(at);
        }
        places.append(text.size());
    }
    QString letters;
    QList<qsizetype> places;
};

QList<Term> termsIn(const QString &plain)
{
    static const QRegularExpression word(u"[a-z]+"_s);
    QList<QPair<qsizetype, qsizetype>> words;
    for (auto found = word.globalMatch(plain); found.hasNext();) {
        const QRegularExpressionMatch match = found.next();
        words.append({match.capturedStart(), match.capturedEnd()});
    }
    QList<Term> terms;
    for (qsizetype first = 0; first < words.size();) {
        QString name;
        qsizetype used = 1;
        Term term{0, 0, {}};
        for (qsizetype last = first; last < words.size() && last < first + LONGEST_TERM; ++last) {
            if (last > first) {
                const QStringView between = QStringView(plain).sliced(words[last - 1].second, words[last].first - words[last - 1].second);
                if (between != u" " && between != u"-" && between != u"")
                    break;
                name += u' ';
            }
            name += QStringView(plain).sliced(words[last].first, words[last].second - words[last].first);
            // The longest one counts.
            if (const auto known = meanings().constFind(name); known != meanings().constEnd()) {
                term = {words[first].first, words[last].second, *known};
                used = last - first + 1;
            }
        }
        if (term.end)
            terms.append(term);
        first += used;
    }
    return terms;
}

struct Candidate
{
    qsizetype start, end;
    QString digits;
    bool possible;
};

QList<Candidate> numbersIn(const QString &plain)
{
    static const QRegularExpression number(uR"((?<![\d/@+=&?#._])(?:\d{6,19}|\d{2,4}(?:([ .\-])\d{2,4})(?:\1\d{2,4}){1,5})(?![\d\w/@=]))"_s);
    static const QRegularExpression money(uR"(^\s*(?:d|dong|vnd|vnđ|k|tr|trieu|nghin|ngan|ty|usd|%)(?![a-z]))"_s);
    QList<Candidate> numbers;
    for (auto found = number.globalMatch(plain); found.hasNext();) {
        const QRegularExpressionMatch match = found.next();
        const QString sign = match.captured(1);
        const QStringList groups = sign.isEmpty() ? QStringList(match.captured()) : match.captured().split(sign);
        const QString digits = groups.join(QString());
        bool possible = digits.size() >= 6 && digits.size() <= 19 && !money.matchView(QStringView(plain).sliced(match.capturedEnd())).hasMatch();
        if (groups.size() > 1) {
            const bool thousands = std::all_of(groups.begin() + 1, groups.end(), [](const QString &group) { return group.size() == 3; });
            // 1.000.000 or 28-12-2026.
            if (thousands && (sign == u"." || groups.last() == u"000"))
                possible = false;
            if (groups.size() == 3 && digits.size() == 8 && (groups[0].size() == 4 || groups[2].size() == 4))
                possible = false;
        }
        numbers.append({match.capturedStart(), match.capturedEnd(), digits, possible});
    }
    return numbers;
}

} // namespace

QString bankName(const QString &bin)
{
    for (const Bank &bank : BANKS) {
        if (bin == QStringView(bank.bin))
            return QString::fromUtf16(bank.name);
    }
    return {};
}

QList<BankNumber> bankNumbersIn(const QString &text)
{
    // Most texts have none, and this is asked for every text on the screen.
    if (std::ranges::count_if(text, [](QChar letter) { return letter >= u'0' && letter <= u'9'; }) < 6)
        return {};
    const Plain plain(text);
    const QString &letters = plain.letters;
    const QList<Candidate> numbers = numbersIn(letters);
    if (numbers.isEmpty())
        return {};
    const QList<Term> terms = termsIn(letters);
    const auto linesBetween = [&](qsizetype from, qsizetype to) { return QStringView(letters).sliced(from, to - from).count(u'\n'); };
    // Whether nothing but signs and spaces is there.
    const auto isGap = [&](qsizetype from, qsizetype to) {
        return std::ranges::none_of(QStringView(letters).sliced(from, to - from), [](QChar letter) { return letter.isLetterOrNumber(); });
    };

    QList<BankNumber> result;
    QList<qsizetype> taken; // where the words are that already belong to a number
    for (qsizetype n = 0; n < numbers.size(); ++n) {
        const Candidate &number = numbers[n];
        if (!number.possible)
            continue;
        const qsizetype from = n ? numbers[n - 1].end : 0;
        const qsizetype to = n + 1 < numbers.size() ? numbers[n + 1].start : letters.size();
        // What is written onto the number has to be a word about it. Otherwise all of it is a code for something else.
        if (number.start && letters[number.start - 1].isLetter()
            && std::ranges::none_of(terms, [&](const Term &term) { return term.end == number.start; }))
            continue;

        const Term *label = nullptr;
        const Term *banks[2][2] = {}; // in the line or near it, before or after
        bool torn = false;            // two different ones at the same place
        for (const Term &term : terms) {
            const bool before = term.end <= number.start;
            if (term.start < from || term.end > to)
                continue;
            const qsizetype lines = before ? linesBetween(term.end, number.start) : linesBetween(number.end, term.start);
            if (!term.isBank()) {
                // The nearest before it, or alone in the line above.
                if (before && (!lines || (lines == 1 && isGap(term.end, number.start))))
                    label = &term;
                continue;
            }
            if (lines > 2 || taken.contains(term.start))
                continue;
            const Term *&known = banks[lines ? 1 : 0][before ? 0 : 1];
            if (known && known->meaning.bin != term.meaning.bin)
                torn = true;
            known = &term;
        }
        if (label && label->meaning.kind == Meaning::Other)
            continue;

        const Term *bank = nullptr;
        for (const auto &[left, right] : banks) {
            if (!left && !right)
                continue;
            bank = left ? left : right;
            torn |= left && right && left->meaning.bin != right->meaning.bin;
            break;
        }
        if (!label) {
            if (!bank)
                continue;
            const bool before = bank->end <= number.start;
            const qsizetype start = before ? bank->end : number.end, end = before ? number.start : bank->start;
            const bool beside = isGap(start, end);
            // A bank somewhere in the same sentence says nothing.
            if (!beside && (bank->meaning.kind == Meaning::UnsureBank || linesBetween(start, end) || end - start > 25))
                continue;
        }
        if (bank)
            taken.append(bank->start);
        const qsizetype start = plain.places[number.start];
        // Numbers of cards are longer, and money goes to them in another way.
        const bool isCard = number.digits.size() >= 16;
        result.append({start, plain.places[number.end - 1] + 1 - start, number.digits, bank && !torn && !isCard ? bank->meaning.bin : QString()});
    }
    return result;
}
