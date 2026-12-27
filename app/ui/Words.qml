pragma Singleton
import QtQuick

// The texts of the interface: `Words.of("chat.empty")`, or with values as in
// `Words.of("chat.drop", { name: "…" })`. See Language.
QtObject {
    function of(key: string, values): string {
        Language.revision; // Whatever shows the text follows a change of language.
        return Language.text(key, values ?? {});
    }
}
