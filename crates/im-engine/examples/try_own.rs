//! Writes the profile of the signed-in account back to the real service exactly as it is, and tells
//! whether it was taken. Nothing is different afterwards. For checking by hand, never for automatic tests.
//!
//! Usage: try_own DATA_FOLDER SERVICE_NAME

use std::path::Path;

use im_auth::{Vault, best_secret_store, refresh};
use im_contacts::{OwnChange, change_me, me};
use im_transport::{HttpClient, record};

fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [folder, service] = &arguments[..] else {
        println!("usage: try_own DATA_FOLDER SERVICE_NAME");
        return;
    };
    if let Some(place) = std::env::var_os("SEMLZ_RECORD") {
        record::keep_in(Path::new(&place));
    }
    let folder = Path::new(folder);
    let id = std::fs::read_dir(folder.join("accounts"))
        .expect("accounts")
        .find_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
        .expect("an account");
    let place = folder.join("accounts").join(format!("{id}"));
    let vault = Vault::new(&place, id, best_secret_store(service, folder).0);
    let mut session = vault.load().expect("the key").expect("a session");
    let http = HttpClient::new(&session.profile.user_agent);
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    runtime.block_on(async {
        refresh(&http, &mut session)
            .await
            .expect("a session that is still good");
        let before = me(&http, &session).await.expect("the profile");
        let who = OwnChange::Who {
            name: before.own_name.clone(),
            birthday: before.birthday.clone(),
            gender: before.gender,
        };
        let about = OwnChange::About(before.about.clone());
        for (what, change) in [("name, birthday, gender", who), ("a few words", about)] {
            let answer = change_me(&http, &session, 1, &change).await;
            println!("{what}: {answer:?}");
        }
        let after = me(&http, &session).await.expect("the profile");
        println!("still the same: {}", before == after);
    });
}
