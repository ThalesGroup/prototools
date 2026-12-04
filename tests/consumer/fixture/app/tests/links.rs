// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

#[test]
fn links_ours_and_a_dev_dependency() {
    let dir = tempfile::tempdir().unwrap();
    assert!(dir.path().exists());
    assert_eq!(consumer_fixture_app::NAME, "consumer-fixture-app");
}
