//! The dvdauthor control file of a hand-made disc, and the programs it refuses.

mod common;

use common::three_scene_program;
use ld_compile::{Command, MenuRef};
use ld_dvd::{Unsupported, dvdauthor_xml};
use ld_ir::VideoStandard;

#[test]
fn three_scenes_give_the_snapshot() {
    let xml = dvdauthor_xml(&three_scene_program(VideoStandard::Pal)).unwrap();
    assert_eq!(xml, include_str!("snapshots/three-scenes.xml"));
}

#[test]
fn the_standard_names_the_video_format() {
    let pal = dvdauthor_xml(&three_scene_program(VideoStandard::Pal)).unwrap();
    let ntsc = dvdauthor_xml(&three_scene_program(VideoStandard::Ntsc)).unwrap();
    assert_eq!(
        ntsc,
        pal.replace("format=\"pal\"", "format=\"ntsc\""),
        "only the format differs"
    );
}

#[test]
fn remote_keys_the_backend_cannot_express_are_refused() {
    let jump = Command::JumpMenu(MenuRef {
        titleset: 1,
        menu: 1,
    });
    let mut program = three_scene_program(VideoStandard::Pal);
    program.remote.r#return = Some(jump);
    assert_eq!(dvdauthor_xml(&program), Err(Unsupported::ReturnKey));

    let mut program = three_scene_program(VideoStandard::Pal);
    program.remote.title = None;
    assert_eq!(dvdauthor_xml(&program), Err(Unsupported::NoTitleKey));

    let mut program = three_scene_program(VideoStandard::Pal);
    program.remote.menu = None;
    assert_eq!(dvdauthor_xml(&program), Err(Unsupported::NoMenuKey));

    let mut program = three_scene_program(VideoStandard::Pal);
    program.titlesets.clear();
    assert_eq!(dvdauthor_xml(&program), Err(Unsupported::NoTitleset));
}
