//! Which microphones, loudspeakers and cameras there are, and which of them somebody has chosen. There is one choice
//! for the whole program, as there is one person in front of it.

use std::sync::{PoisonError, RwLock};

use cpal::traits::{DeviceTrait, HostTrait};

use crate::Output;
use crate::camera::cameras;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind {
    Microphone,
    Loudspeaker,
    Camera,
}

/// One that is plugged in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceName {
    /// As the system knows it. Stays the same when it is plugged in again.
    pub id: String,
    pub name: String,
}

/// Empty is the one that the system prefers.
static CHOSEN: RwLock<[String; 3]> = RwLock::new([String::new(), String::new(), String::new()]);

/// Uses this one from now on, also in a call that is going on. If it is not there, or cannot be used, the one that
/// the system prefers takes its place. That one is also meant by an empty id.
pub fn choose_device(kind: DeviceKind, id: &str) {
    let mut chosen = CHOSEN.write().unwrap_or_else(PoisonError::into_inner);
    id.clone_into(&mut chosen[kind as usize]);
}

pub fn chosen_device(kind: DeviceKind) -> String {
    CHOSEN.read().unwrap_or_else(PoisonError::into_inner)[kind as usize].clone()
}

/// Cheap enough to be asked all the time.
pub fn is_chosen(kind: DeviceKind, id: &str) -> bool {
    CHOSEN.read().unwrap_or_else(PoisonError::into_inner)[kind as usize] == id
}

/// Those that are plugged in. Takes a moment.
pub fn devices(output: Output, kind: DeviceKind) -> Vec<DeviceName> {
    match (kind, output) {
        (DeviceKind::Camera, _) => cameras(output),
        (DeviceKind::Microphone, Output::Deaf) => Vec::new(),
        (_, Output::Loudspeaker) => sound_devices(kind),
        _ => test_devices(),
    }
}

pub(crate) fn test_devices() -> Vec<DeviceName> {
    let name = |n| DeviceName {
        id: format!("test-{n}"),
        name: format!("Test {n}"),
    };
    vec![name(1), name(2)]
}

fn sound_devices(kind: DeviceKind) -> Vec<DeviceName> {
    let host = cpal::default_host();
    let Ok(all) = host.devices() else {
        return Vec::new();
    };
    let mut list: Vec<DeviceName> = Vec::new();
    for device in all {
        let fits = match kind {
            DeviceKind::Microphone => device.supports_input(),
            _ => device.supports_output(),
        };
        let (true, Ok(id), Ok(description)) = (fits, device.id(), device.description()) else {
            continue;
        };
        let name = description.name().lines().next().unwrap_or_default();
        // ALSA has a dozen names for each thing. These are the ones that take sound of every kind.
        let is_linux = cfg!(target_os = "linux");
        if is_linux && (!id.id().starts_with("plughw:") || list.iter().any(|one| one.name == name))
        {
            continue;
        }
        list.push(DeviceName {
            id: id.to_string(),
            name: name.to_owned(),
        });
    }
    list
}

/// The chosen one, if it is there, and then the one that the system prefers.
pub(crate) fn wanted_devices(kind: DeviceKind) -> impl Iterator<Item = cpal::Device> {
    let host = cpal::default_host();
    let id = chosen_device(kind).parse::<cpal::DeviceId>().ok();
    let chosen = id
        .filter(|id| id.host() == host.id())
        .and_then(|id| host.device_by_id(&id));
    let preferred = match kind {
        DeviceKind::Microphone => host.default_input_device(),
        _ => host.default_output_device(),
    };
    chosen.into_iter().chain(preferred)
}
