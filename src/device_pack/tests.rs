use super::*;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
const TEST_KEY: &str = include_str!("../../protocols/fixtures/public.txt");
const FIRST: &[u8] = include_bytes!("../../protocols/fixtures/1.json");
const SECOND: &[u8] = include_bytes!("../../protocols/fixtures/2.json");
const THIRD: &[u8] = include_bytes!("../../protocols/fixtures/3.json");
const CONFLICT: &[u8] = include_bytes!("../../protocols/fixtures/4.json");
const FUTURE: &[u8] = include_bytes!("../../protocols/fixtures/5.json");
const EXPIRED: &[u8] = include_bytes!("../../protocols/fixtures/6.json");
const CHANGED: &[u8] = include_bytes!("../../protocols/fixtures/7.json");
const APP: &str = "1.6.0";

#[test]
fn compiled_additions_pass_the_runtime_validator() {
    let data = include_str!(concat!(env!("OUT_DIR"), "/device-channel.json"));
    let v: serde_json::Value = serde_json::from_str(data).unwrap();
    let revision = v["revision"].as_u64().unwrap() as u32;
    Rules::load(data, revision).unwrap();
}

fn with_repo(f: impl FnOnce(&Repository)) {
    static ID: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "xb-pack-{}-{}-{}",
        std::process::id(),
        ID.fetch_add(1, Ordering::Relaxed),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let repo = Repository { channel: Channel::Official,
        dir: dir.clone(),
        key: TEST_KEY,
        app: APP,
    };
    f(&repo);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn signed_capacity_boundary_installs_and_reloads_offline() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    // Rebuild the synthetic 1 MiB payload signed by tools/device-pack.ps1 -TestFixtures.
    let recipe: serde_json::Value =
        serde_json::from_str(include_str!("../../protocols/fixtures/capacity.json")).unwrap();
    let row = recipe["row"].as_str().unwrap();
    let mut data = recipe["prefix"].as_str().unwrap().to_owned();
    for id in 0x8000..=0x8fff {
        if id != 0x8000 {
            data.push(',');
        }
        data.push_str(&row.replace("8000", &format!("{id:04X}")));
    }
    let overflow = format!("{data},{}]}}", row.replace("8000", "9000"));
    assert!(overflow.len() < PAYLOAD_LIMIT);
    assert!(Rules::load(&overflow, 2).is_err());
    data.push_str("]}");
    data.push_str(&" ".repeat(PAYLOAD_LIMIT - data.len()));
    assert!(Rules::load(&format!("{data} "), 2).is_err());
    let mut bundle = serde_json::to_vec(&serde_json::json!({
        "manifest":recipe["manifest"],"signature":recipe["signature"],"data":STANDARD.encode(data)
    }))
    .unwrap();
    assert!(bundle.len() <= verify::LIMIT);
    bundle.resize(verify::LIMIT, b' ');
    let key = recipe["public"].as_str().unwrap();
    with_repo(|temp| {
        let repo = Repository { channel: Channel::Official,
            dir: temp.dir.clone(),
            key,
            app: APP,
        };
        let installed = repo.install(&bundle, &repo.startup()).unwrap();
        assert_eq!(installed.rules.count(), 4096);
        assert_eq!(repo.startup().rules.count(), 4096);
    });
    bundle.push(b' ');
    assert_eq!(
        verify::verify(&bundle, key, APP).unwrap_err(),
        Error::Invalid
    );
}

#[test]
fn signed_combo_mouse_rule_matches_staged_data_after_install_and_restart() {
    use crate::autostart::AutoStartPath::{Registry, WinRt};
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../protocols/fixtures/rapoo-1235.json")).unwrap();
    let bundle = serde_json::to_vec(&fixture["bundle"]).unwrap();
    assert_eq!(verify::verify(&bundle, verify::PUBLIC, APP).unwrap_err(), Error::Signature);
    let staged: serde_json::Value = serde_json::from_str(MERGED).unwrap();
    let rules = Rules::load(MERGED, staged["revision"].as_u64().unwrap() as u32).unwrap();
    let mouse = crate::hid::HidInterface {
        vendor_id: 0x24ae, product_id: 0x1235, usage_page: 0xff00, usage: 2,
        input_len: 7, output_len: 7, feature_len: 0, path: "synthetic-combo".into(),
        product: "Rapoo Gaming Device".into(), serial: String::new(),
    };
    let sample = [0xbb, 0xb0, 0x71, 0x60, 0x09, 0x01, 0x09];
    with_repo(|temp| {
        for kind in [Registry, WinRt] {
            let repo = Repository { channel: Channel::Official,
                dir: cache_path(&temp.dir, kind).unwrap(),
                key: fixture["public"].as_str().unwrap(), app: APP,
            };
            let initial = repo.startup();
            assert!(initial.rules.replay_match(&mouse, &sample).is_none());
            let local_file = temp.dir.join(format!("local-{kind:?}.json"));
            let local_source = include_str!("../../protocols/example-trial.json")
                .replace("F001", "1235")
                .replace("0002", "000E");
            let local = crate::backends::readonly_table::templates::local_fixture(&local_file, &local_source);
            let local_interface = crate::hid::HidInterface { usage: 0xe, ..mouse.clone() };
            assert!(local.replay_match(&local_interface, &initial.rules, &sample).is_some());
            let original = fs::read(&local_file).unwrap();
            repo.install(&bundle, &initial).unwrap();
            let live = repo.startup();
            assert_eq!(live.revision, 2);
            assert!(rules.extends(&live.rules));
            assert_eq!(live.rules.replay_match(&mouse, &sample), Some(("Rapoo 2-in-1 Mouse", 9)));
            assert!(local.rows(&live.rules).next().unwrap().official);
            assert!(local.replay_match(&local_interface, &live.rules, &sample).is_none());
            local.export((0x24ae, 0x1235), &temp.dir.join(format!("export-{kind:?}.json"))).unwrap();
            for other in [
                crate::hid::HidInterface { input_len: 10, ..mouse.clone() },
                crate::hid::HidInterface { product_id: 0x1230, ..mouse.clone() },
                crate::hid::HidInterface { usage: 0xe, ..mouse.clone() },
            ] {
                assert!(live.rules.replay_match(&other, &sample).is_none());
            }
            assert!(live.rules.replay_match(&mouse, &sample[..6]).is_none());
            fs::write(repo.dir.join(format!("{}.json", verify::hash(&bundle).unwrap())), b"broken").unwrap();
            let fallback = repo.startup();
            assert_eq!(fallback.revision, BASE);
            assert!(fallback.rules.replay_match(&mouse, &sample).is_none());
            assert!(local.replay_match(&local_interface, &fallback.rules, &sample).is_some());
            assert_eq!(fs::read(&local_file).unwrap(), original);
        }
    });
}

#[test]
fn signed_multi_vendor_update_survives_restart_and_falls_back_to_legacy() {
    // Both synthetic revisions share one disposable test key.
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../protocols/fixtures/mixed.json")).unwrap();
    let legacy = serde_json::to_vec(&fixture["r2"]).unwrap();
    let mixed = serde_json::to_vec(&fixture["r3"]).unwrap();
    assert_eq!(
        verify::verify(&mixed, verify::PUBLIC, APP).unwrap_err(),
        Error::Signature
    );
    with_repo(|temp| {
        let repo = Repository { channel: Channel::Official,
            dir: temp.dir.clone(),
            key: fixture["public"].as_str().unwrap(),
            app: APP,
        };
        let old = repo.install(&legacy, &repo.startup()).unwrap();
        assert_eq!(old.rules.count(), 1);
        repo.install(&mixed, &old).unwrap();
        let live = repo.startup();
        assert_eq!((live.revision, live.rules.count()), (3, 3));
        assert!(live.rules.extends(&old.rules));
        let file = repo
            .dir
            .join(format!("{}.json", verify::hash(&mixed).unwrap()));
        fs::write(file, b"broken").unwrap();
        let fallback = repo.startup();
        assert!(fallback.fallback);
        assert_eq!((fallback.revision, fallback.rules.count()), (2, 1));
    });
}

#[test]
fn portable_and_msix_install_independently_from_the_registry_and_refresh_once() {
    use crate::autostart::AutoStartPath::{Registry, Unknown, WinRt};
    use std::time::{Duration, Instant};

    fn wait(c: &mut Controller) -> bool {
        let started = Instant::now();
        loop {
            if let Some(refresh) = c.poll() {
                assert_eq!(c.poll(), None);
                return refresh;
            }
            assert!(started.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../protocols/fixtures/mixed.json")).unwrap();
    let legacy = serde_json::to_vec(&fixture["r2"]).unwrap();
    let mixed = serde_json::to_vec(&fixture["r3"]).unwrap();
    let mouse = crate::hid::HidInterface {
        vendor_id: 0x248a,
        product_id: 0xf001,
        usage_page: 0xff05,
        usage: 1,
        input_len: 9,
        output_len: 0,
        feature_len: 0,
        path: r"\\?\hid#vid_248a&pid_f001&mi_02&col01#synthetic#{hid}".into(),
        product: String::new(),
        serial: String::new(),
    };
    let sample = [9, 67, 0, 0, 0, 0, 0, 0, 0];
    with_repo(|root| {
        assert_eq!(cache_path(&root.dir, Unknown), Err(Error::Disk));
        let repo = |kind| Repository { channel: Channel::Official,
            dir: cache_path(&root.dir, kind).unwrap(),
            key: fixture["public"].as_str().unwrap(),
            app: APP,
        };
        assert_ne!(repo(Registry).dir, repo(WinRt).dir);
        for (kind, other) in [(Registry, WinRt), (WinRt, Registry)] {
            let this = repo(kind);
            let sibling = repo(other);
            let before = sibling.startup().revision;
            assert_eq!(this.startup().revision, BASE);
            let old = this.install(&legacy, &this.startup()).unwrap();
            let old_scan = old.rules.clone();
            let state = Arc::new(RwLock::new(old));
            let mut c = Controller::default();
            let start = |c: &mut Controller, install: bool| {
                let shared = state.clone();
                let key = this.key.to_owned();
                let dir = this.dir.clone();
                let pack = mixed.clone();
                c.start_with(install, move |candidate| {
                    let repo = Repository { channel: Channel::Official, dir, key: &key, app: APP };
                    update(candidate, &repo, &shared, || {
                        assert!(!install, "installation must use cached signed bytes");
                        registry::fetch(|url, _, _, _| {
                            if url.ends_with("/manifests/stable-v2") {
                                Ok(serde_json::to_vec(&serde_json::json!({
                                    "schemaVersion":2,
                                    "mediaType":"application/vnd.oci.image.manifest.v1+json",
                                    "artifactType":"application/vnd.x-battery.device-pack.v1+json",
                                    "layers":[{
                                        "mediaType":"application/vnd.x-battery.device-pack.v1+json",
                                        "size":pack.len(),"digest":format!("sha256:{}",verify::hash(&pack).unwrap())
                                    }]
                                })).unwrap())
                            } else if url.contains("/blobs/") {
                                Ok(pack.clone())
                            } else {
                                assert!(url.contains("/token?"));
                                Ok(br#"{"token":"test"}"#.to_vec())
                            }
                        }).map(|(_, bytes)| bytes)
                    })
                });
            };
            start(&mut c, false);
            c.start_with(false, |_| panic!("duplicate check"));
            assert!(!wait(&mut c));
            assert!(c.candidate.is_some());
            assert_eq!(this.startup().revision, 2);
            start(&mut c, true);
            assert!(wait(&mut c));
            assert_eq!(old_scan.replay_match(&mouse, &sample), None);
            let live = state.read().unwrap().clone();
            assert_eq!(
                live.rules.replay_match(&mouse, &sample),
                Some(("Mouse", 67))
            );
            assert_eq!(live.rules.replay_match(&mouse, &sample[..8]), None);
            let mut other_endpoint = mouse.clone();
            other_endpoint.path = mouse.path.replace("mi_02", "mi_01");
            assert_eq!(live.rules.replay_match(&other_endpoint, &sample), None);
            assert_eq!(this.startup().revision, 3);
            assert_eq!(sibling.startup().revision, before);
            assert!(matches!(
                update(None, &this, &state, || Err(Error::Network)),
                Err(Error::Network)
            ));
            assert_eq!(state.read().unwrap().revision, 3);
        }
        let corrupt = |kind, bytes: &[u8]| {
            fs::write(
                repo(kind)
                    .dir
                    .join(format!("{}.json", verify::hash(bytes).unwrap())),
                b"broken",
            )
            .unwrap()
        };
        corrupt(Registry, &mixed);
        assert_eq!(repo(Registry).startup().revision, 2);
        assert_eq!(repo(WinRt).startup().revision, 3);
        corrupt(Registry, &legacy);
        assert_eq!(repo(Registry).startup().revision, BASE);
        corrupt(WinRt, &mixed);
        assert_eq!(repo(WinRt).startup().revision, 2);
        assert!(matches!(
            repo(WinRt).check(&legacy, &repo(WinRt).startup()),
            Err(Error::Older)
        ));
    });
}

#[test]
fn signed_baseline_never_installs_or_replaces_newer_data() {
    with_repo(|repo| {
        let live = repo.startup();
        assert!(repo.check(FIRST, &live).unwrap().is_none());
        assert_eq!(fs::read_dir(&repo.dir).unwrap().count(), 0);
        let second = repo.install(SECOND, &live).unwrap();
        assert_eq!(repo.check(FIRST, &second).unwrap_err(), Error::Older);
    });
}

#[test]
fn signed_fixtures_use_an_independent_key_and_enforce_app_bounds() {
    assert_ne!(verify::PUBLIC.trim(), TEST_KEY.trim());
    assert_eq!(
        verify::verify(SECOND, verify::PUBLIC, APP).unwrap_err(),
        Error::Signature
    );
    let verified = verify::verify(THIRD, TEST_KEY, APP).unwrap();
    assert_eq!(verified.revision, 3);
    assert_eq!(verified.rules.count(), 2);
    for (sample, reason) in [
        (CONFLICT, Error::Conflict),
        (EXPIRED, Error::Incompatible),
        (FUTURE, Error::Incompatible),
    ] {
        assert_eq!(verify::verify(sample, TEST_KEY, APP).unwrap_err(), reason);
    }
    assert!(verify::verify(&vec![0; verify::LIMIT + 1], TEST_KEY, APP).is_err());
}

#[test]
fn manifest_signature_and_payload_are_bound_together() {
    let other: serde_json::Value = serde_json::from_slice(THIRD).unwrap();
    for field in ["manifest", "signature", "data"] {
        let mut sample: serde_json::Value = serde_json::from_slice(SECOND).unwrap();
        sample[field] = other[field].clone();
        let raw = serde_json::to_vec(&sample).unwrap();
        assert!(verify::verify(&raw, TEST_KEY, APP).is_err());
    }
}

#[test]
fn discarding_a_download_releases_it_without_installing_or_modifying_the_active_pack() {
    with_repo(|repo| {
        let (tx, rx) = mpsc::channel();
        let mut controller = Controller {
            pending: Some(rx),
            ..Default::default()
        };
        tx.send(check(SECOND.to_vec(), repo, &repo.startup()))
            .unwrap();
        assert_eq!(controller.poll(), Some(false));
        assert_eq!(controller.view().2, Some(true));
        controller.discard();
        assert!(controller.candidate.is_none());
        assert_eq!(controller.view().2, Some(false));
        assert_eq!(repo.startup().revision, BASE);
        assert_eq!(fs::read_dir(&repo.dir).unwrap().count(), 0);
    });
}

#[test]
fn signed_check_waits_for_explicit_install_and_survives_offline_restart() {
    with_repo(|repo| {
        let before = repo.startup();
        let (tx, rx) = mpsc::channel();
        let mut controller = Controller {
            pending: Some(rx),
            ..Default::default()
        };
        assert_eq!(controller.view().2, None);
        tx.send(check(SECOND.to_vec(), repo, &before)).unwrap();
        assert_eq!(controller.poll(), Some(false));
        assert_eq!(controller.view().2, Some(true));
        assert_eq!(fs::read_dir(&repo.dir).unwrap().count(), 0);
        let pending = controller.candidate.unwrap();
        let second = repo.install(&pending.bytes, &before).unwrap();
        assert_eq!(repo.startup().revision, 2);
        assert!(repo.check(SECOND, &second).unwrap().is_none());
        assert_eq!(repo.install(CHANGED, &second).unwrap_err(), Error::Conflict);
        let third = repo.install(THIRD, &second).unwrap();
        assert_eq!(repo.startup().revision, 3);
        assert_eq!(second.rules.count(), 1);
        assert_eq!(third.rules.count(), 2);
        assert_eq!(repo.install(SECOND, &third).unwrap_err(), Error::Older);
        assert_eq!(repo.install(CONFLICT, &third).unwrap_err(), Error::Conflict);
        assert_eq!(repo.startup().revision, 3);
    });
}

#[test]
fn broken_package_recovers_previous_or_builtin_and_retains_high_water_mark() {
    with_repo(|repo| {
        let second = repo.install(SECOND, &repo.startup()).unwrap();
        repo.install(THIRD, &second).unwrap();
        let corrupt = |bytes| {
            fs::write(
                repo.dir
                    .join(format!("{}.json", verify::hash(bytes).unwrap())),
                b"broken",
            )
            .unwrap()
        };
        corrupt(THIRD);
        let fallback = repo.startup();
        assert!(fallback.fallback);
        assert_eq!(fallback.revision, 2);
        assert_eq!(repo.install(SECOND, &fallback).unwrap_err(), Error::Older);
        // The identical, signed latest artifact can repair damage.
        repo.install(THIRD, &fallback).unwrap();
        assert_eq!(repo.startup().revision, 3);
        corrupt(THIRD);
        corrupt(SECOND);
        let builtin = repo.startup();
        assert!(builtin.fallback);
        assert_eq!(builtin.revision, BASE);
        assert_eq!(repo.install(SECOND, &builtin).unwrap_err(), Error::Older);
        fs::write(repo.dir.join("active.json"), b"invalid").unwrap();
        assert_eq!(repo.startup().revision, BASE);
        assert_eq!(repo.install(THIRD, &builtin).unwrap_err(), Error::Disk);
    });
}

#[test]
fn failed_commit_or_interrupted_staging_keeps_previous_pointer() {
    use std::os::windows::fs::OpenOptionsExt;
    with_repo(|repo| {
        let live = repo.install(SECOND, &repo.startup()).unwrap();
        let concurrent = fs::OpenOptions::new()
            .write(true)
            .share_mode(0)
            .open(repo.dir.join("install.lock"))
            .unwrap();
        assert_eq!(repo.install(THIRD, &live).unwrap_err(), Error::Disk);
        drop(concurrent);
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(repo.dir.join("active.json"))
            .unwrap();
        assert_eq!(repo.install(THIRD, &live).unwrap_err(), Error::Disk);
        drop(lock);
        assert_eq!(repo.startup().revision, 2);
        repo.install(THIRD, &live).unwrap();
        assert_eq!(repo.startup().revision, 3);
    });
}

#[test]
fn extension_is_optional_independent_and_survives_restart_until_uninstalled() {
    let fixture:serde_json::Value = serde_json::from_str(include_str!("../../protocols/fixtures/batteryhub.json")).unwrap();
    let public = fixture["public"].as_str().unwrap();
    let first = serde_json::to_vec(&fixture["bundles"][0]).unwrap();
    let next = serde_json::to_vec(&fixture["bundles"][1]).unwrap();
    assert!(verify::verify(&first, public, "2.0.0").is_err());
    assert!(verify::verify_for(SECOND, TEST_KEY, "2.0.0",Channel::BatteryHub).is_err());
    assert!(verify::verify_for(&first, public,"1.6.1",Channel::BatteryHub).is_err());
    with_repo(|official| {
        official.install(SECOND,&official.startup()).unwrap();
        assert_eq!(official.uninstall_extension(),Err(Error::Invalid));
        let repo=Repository{channel:Channel::BatteryHub,dir:official.dir.join("batteryhub-v1"),key:public,app:"2.0.0-beta.1"};
        use extension::{Action,execute};
        let active=RwLock::new(repo.startup());
        let view=extension::Extension::default();
        assert_eq!(view.view().primary.1,Some(Action::Download));
        assert!(!repo.dir.exists());
        assert_eq!(active.read().unwrap().rules.count(),0);
        assert!(execute(Action::Download,None,&repo,&active,|| Ok(vec![1])).is_err());
        assert_eq!(repo.startup().rules.count(),0);
        assert!(matches!(execute(Action::Download,None,&repo,&active,||Ok(first.clone())),Ok(Outcome::Installed)));
        assert_eq!(repo.startup().rules.count(),1);
        let Ok(Outcome::Ready(candidate)) = execute(Action::Check,None,&repo,&active,||Ok(next.clone())) else {panic!()};
        assert_eq!(candidate.count,2);
        assert_eq!(repo.startup().revision,2);
        assert!(matches!(execute(Action::Install,Some(candidate),&repo,&active,||panic!()),Ok(Outcome::Installed)));
        assert_eq!(repo.startup().rules.count(),2);
        assert!(matches!(repo.install(&first,&repo.startup()),Err(Error::Older)));
        assert!(execute(Action::Confirm,None,&repo,&active,||panic!()).is_ok());
        assert_eq!(active.read().unwrap().rules.count(),0);
        assert_eq!(repo.startup().revision,BASE);
        assert_eq!(official.startup().revision,2);
        assert_eq!(std::fs::read_dir(&repo.dir).unwrap().count(),1);
    });
}

#[test]
fn extension_profiles_reject_foreign_commands_and_duplicate_ids() {
    let row=serde_json::json!({"id":"03F0:FA00","profile":"bh-raigor-03f0","name":"Example"});
    for rows in [
        serde_json::json!([row,row]),serde_json::json!([]),
        serde_json::json!([{"id":"03F0:FA00","name":"test","profile":"bh-raigor-03f0","command":[1]}]),
        serde_json::json!([{"id":"373B:FA00","name":"test","profile":"bh-raigor-03f0"}]),
        serde_json::json!([{"id":"363C:FA00","name":"test","profile":"ajazz-hechi-363c"}]),
    ] {
        let data=serde_json::json!({"schema":1,"revision":2,"devices":rows}).to_string();
        assert!(Rules::load_extension(&data,2).is_err());
    }
}
