//! In a program of its own, because the choice is one for everything in it.

use im_codec::{Camera, DeviceKind, Output, choose_device, devices, is_chosen};

#[test]
fn the_chosen_camera_is_used_if_it_is_there() {
    let brightness = || {
        let mut camera = Camera::open_wanted(Output::Nowhere).unwrap();
        let picture = camera.take().unwrap().unwrap();
        picture.i420.iter().take(320 * 240).copied().max().unwrap()
    };
    let list = devices(Output::Nowhere, DeviceKind::Camera);
    assert_eq!(list.len(), 2);
    assert!(is_chosen(DeviceKind::Camera, ""));
    let first = brightness();
    choose_device(DeviceKind::Camera, &list[1].id);
    assert!(brightness() < first / 2);
    assert!(
        is_chosen(DeviceKind::Microphone, ""),
        "one does not change the other"
    );
    choose_device(DeviceKind::Camera, "one that is at home");
    assert_eq!(brightness(), first);
}

#[test]
fn who_has_no_microphone_sees_none() {
    assert!(devices(Output::Deaf, DeviceKind::Microphone).is_empty());
    assert_eq!(devices(Output::Deaf, DeviceKind::Loudspeaker).len(), 2);
    // Asking the system does no harm, whatever it has.
    for kind in [
        DeviceKind::Microphone,
        DeviceKind::Loudspeaker,
        DeviceKind::Camera,
    ] {
        for device in devices(Output::Loudspeaker, kind) {
            assert!(!device.id.is_empty() && !device.name.is_empty());
        }
    }
}
