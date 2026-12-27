//! Tries what can be done in a group at the real service, and undoes each change again. Members see that
//! something happened, so only use a group made for testing.
//!
//! Usage: try_group DATA_FOLDER SERVICE_NAME NAME_OF_THE_GROUP

use std::path::Path;

use im_auth::{Vault, best_secret_store, refresh};
use im_contacts::{GroupAct, group_act, groups_with, join, load_group, look_at_link};
use im_model::{ConversationKind, GroupSetting};
use im_transport::{HttpClient, record};

fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [folder, service, name] = &arguments[..] else {
        println!("usage: try_group DATA_FOLDER SERVICE_NAME NAME_OF_THE_GROUP");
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
        let directory = im_contacts::fetch_directory(&http, &session).await;
        let groups = directory.expect("contacts").groups.expect("groups");
        let mut named = groups.iter().filter(|group| group.name == *name);
        let group = named.next().expect("a group with that name");
        assert!(named.next().is_none(), "several groups have that name");
        assert_eq!(group.id.kind, ConversationKind::Group);
        let id = &*group.id.remote_id;
        let load = async || load_group(&http, &session, id).await.expect("the group");
        let act = async |act: GroupAct| {
            let shown = format!("{act:?}");
            let shown = shown
                .split(['(', ' '])
                .next()
                .unwrap_or_default()
                .to_owned();
            let result = group_act(&http, &session, id, &act).await;
            println!("{shown}: {result:?}");
        };
        let before = load().await;
        println!(
            "role {:?}, {} members, {} waiting, settings {:?}, link {}",
            before.role,
            before.members.len(),
            before.waiting.len(),
            before.settings,
            !before.link.is_empty()
        );
        for member in &before.members {
            if member.id != session.remote_uid {
                let common = groups_with(&http, &session, &member.id).await;
                println!("groups in common: {}", common.len());
            }
        }
        act(GroupAct::Rename(format!("{name} +"))).await;
        println!("renamed: {}", load().await.name == format!("{name} +"));
        act(GroupAct::Rename(name.clone())).await;
        println!("and back: {}", load().await.name == *name);
        if !before.is_managed_by_us() {
            return;
        }
        let setting = GroupSetting::PollsLocked;
        let had = before.has(setting);
        act(GroupAct::Set(setting, !had)).await;
        println!("changed: {}", load().await.has(setting) != had);
        act(GroupAct::Set(setting, had)).await;
        println!("as before: {}", load().await.settings == before.settings);
        if before.link.is_empty() {
            act(GroupAct::OpenLink).await;
            let link = load().await.link;
            println!("a link: {}", !link.is_empty());
            let seen = look_at_link(&http, &session, &link).await;
            println!("leads to it: {:?}", seen.map(|info| info.id == id));
            println!("join: {:?}", join(&http, &session, &link).await);
            act(GroupAct::CloseLink).await;
            println!("closed: {}", load().await.link.is_empty());
            let gone = look_at_link(&http, &session, &link).await;
            println!("afterwards: {:?}", gone.map(|_| ()));
        }
    });
}
