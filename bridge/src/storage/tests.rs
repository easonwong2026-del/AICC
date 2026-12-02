use super::*;

#[test]
fn bundle_data_paths_and_symlinks_redirect_to_application_support() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let app = home.join("AICC.app");
    let support = home.join("support");
    let helper = app.join("Contents/Helpers/aicc-bridge");
    fs::create_dir(&app).unwrap();
    let expected = home.canonicalize().unwrap().join("support/data");
    for configured in [None, Some(&app.join("new/data") as &Path)] {
        assert_eq!(data_root(configured, &helper, &support).unwrap(), expected);
    }
    let link = home.join("alias");
    std::os::unix::fs::symlink(&app, &link).unwrap();
    assert_eq!(
        data_root(Some(&link.join("new/data")), &helper, &support).unwrap(),
        expected
    );
    let allowed = home.join("explicit");
    assert_eq!(
        data_root(Some(&allowed), &helper, &support).unwrap(),
        home.canonicalize().unwrap().join("explicit")
    );
    assert_eq!(fs::read_dir(app).unwrap().count(), 0);
}

#[test]
fn lock_and_private_atomic_write_refuse_symlinks_to_bundle_files() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let protected = root.join("signed_file");
    fs::write(&protected, b"original").unwrap();
    std::os::unix::fs::symlink(&protected, root.join("host_id.lock")).unwrap();
    assert!(host_id(root).is_err());
    fs::remove_file(root.join("host_id.lock")).unwrap();
    std::os::unix::fs::symlink(&protected, root.join("host_id")).unwrap();
    assert_ne!(host_id(root).unwrap(), "original");
    assert_eq!(fs::read(&protected).unwrap(), b"original");
}
