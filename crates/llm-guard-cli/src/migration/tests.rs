use super::*;
use llm_guard_credentials::{CredentialError, CredentialStore};
use std::{cell::RefCell, collections::HashMap, path::PathBuf};

#[derive(Default)]
struct Fake {
    items: RefCell<HashMap<String, String>>,
    change: Option<PathBuf>,
    interrupt: bool,
}
impl CredentialStore for Fake {
    fn environment(&self, _: &str) -> Result<String, CredentialError> {
        panic!("unexpected environment access")
    }
    fn keychain(&self, _: &str, account: &str) -> Result<String, CredentialError> {
        if let Some(path) = &self.change {
            fs::write(path, "external edit").unwrap();
        }
        if self.interrupt {
            return Err(CredentialError::Cancelled);
        }
        self.items
            .borrow()
            .get(account)
            .cloned()
            .ok_or(CredentialError::Missing)
    }
}
impl ImportStore for Fake {
    fn create(&self, _: &str, account: &str, secret: &str) -> Result<(), CredentialError> {
        assert!(self
            .items
            .borrow_mut()
            .insert(account.into(), secret.into())
            .is_none());
        Ok(())
    }
    fn discard(&self, _: &str, account: &str) -> Result<(), CredentialError> {
        if self.interrupt {
            return Err(CredentialError::Denied);
        }
        self.items.borrow_mut().remove(account);
        Ok(())
    }
}
fn command(rollback: bool) -> Command {
    Command::Migrate {
        apply: !rollback,
        rollback,
        consent: true,
        dry_run: false,
    }
}
const YAML: &str =
    "- name: openai\n  api_key: synthetic-sentinel\n- name: ollama\n  model: offline\n";

#[test]
fn preview_and_refused_consent_leave_no_artifacts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.yaml");
    fs::write(&path, YAML).unwrap();
    let store = Fake::default();
    for apply in [false, true] {
        let c = Command::Migrate {
            apply,
            rollback: false,
            consent: false,
            dry_run: !apply,
        };
        assert_eq!(run(c, None, Some(&path), &store).is_ok(), !apply);
    }
    assert!(store.items.borrow().is_empty());
    assert_eq!(fs::read_to_string(path).unwrap(), YAML);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn reversible_without_plaintext_backup() {
    for (name,input) in [("profiles.yaml",YAML),("general.toml","schema_version=1\n[llm]\nprovider='openai'\napi_key='synthetic-sentinel'\n[scanner]\nmax_input_bytes=50\n"),("general.json",r#"{"llm":{"provider":"openai","api_key":"synthetic-sentinel"}}"#),("general.yaml","llm:\n  provider: openai\n  api_key: synthetic-sentinel\n")]{
        let dir=tempfile::tempdir().unwrap();
        let path=dir.path().join(name);
        fs::write(&path,input).unwrap();
        let store=Fake::default();
        let (config,profiles)=if name.starts_with("general"){(Some(path.as_path()),None)}else{(None,Some(path.as_path()))};
        run(command(false),config,profiles,&store).unwrap();
        for entry in fs::read_dir(dir.path()).unwrap(){
            let file=entry.unwrap().path();
            assert!(!fs::read_to_string(&file).unwrap().contains("synthetic-sentinel"));
            assert_eq!(fs::metadata(file).unwrap().mode() & 0o077,0);
        }
        if profiles.is_some(){ProviderProfiles::load(&path).unwrap();}
        let clean=fs::read_to_string(&path).unwrap();
        fs::write(&path,format!("{clean}\n")).unwrap();
        assert!(run(command(true),config,profiles,&store).is_err());
        fs::write(&path,clean).unwrap();
        run(command(true),config,profiles,&store).unwrap();
        let restored=fs::read_to_string(path).unwrap();
        assert!(restored.contains("LLM_GUARD_IMPORTED_KEY_1"));
        assert!(!restored.contains("synthetic-sentinel"));
        assert_eq!(store.items.borrow().len(),1);
    }
}

#[test]
fn cleanup_after_interruption_or_concurrent_edit() {
    for interrupt in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.yaml");
        fs::write(&path, YAML).unwrap();
        let mut store = Fake {
            interrupt,
            change: (!interrupt).then(|| path.clone()),
            ..Default::default()
        };
        store
            .items
            .borrow_mut()
            .insert("existing".into(), "preserved".into());
        assert!(run(command(false), None, Some(&path), &store).is_err());
        if interrupt {
            store.interrupt = false;
            run(command(true), None, Some(&path), &store).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), YAML);
        } else {
            assert_eq!(fs::read_to_string(&path).unwrap(), "external edit");
        }
        assert_eq!(store.items.borrow().len(), 1);
        assert!(store.items.borrow().contains_key("existing"));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
