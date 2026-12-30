use super::*;
use std::cell::Cell;

struct Store {
    reads: Cell<usize>,
    failure: Option<CredentialError>,
}

impl CredentialStore for Store {
    fn environment(&self, variable: &str) -> Result<String, CredentialError> {
        assert_eq!(variable, "ACCOUNT_KEY");
        self.reads.set(self.reads.get() + 1);
        Ok("env-sentinel".into())
    }

    fn keychain(&self, endpoint: &str, account: &str) -> Result<String, CredentialError> {
        assert_eq!(endpoint, "https://api.openai.com/v1");
        self.reads.set(self.reads.get() + 1);
        if let Some(error) = self.failure {
            return Err(error);
        }
        match account {
            "work" => Ok("work-sentinel".into()),
            "home" => Ok("home-sentinel".into()),
            _ => Err(CredentialError::Missing),
        }
    }
}

fn profile() -> ProviderProfile {
    ProviderProfile {
        name: "openai".into(),
        keychain_account: Some("work".into()),
        ..Default::default()
    }
}

#[test]
fn references_are_exclusive_and_never_serialize_resolved_credentials() {
    let store = Store {
        reads: Cell::new(0),
        failure: None,
    };
    let mut profile = profile();
    for account in ["work", "home"] {
        profile.keychain_account = Some(account.into());
        let settings = profile.resolve_with(HashMap::new(), &store).unwrap();
        assert!(settings.api_key == format!("{account}-sentinel"));
        assert!(!format!("{settings:?}").contains("sentinel"));
        let yaml = serde_yaml::to_string(&profile).unwrap();
        assert!(yaml.contains(account) && !yaml.contains("sentinel"));
    }
    profile.api_key_env = Some("ACCOUNT_KEY".into());
    assert!(profile.resolve_with(HashMap::new(), &store).is_err());
    profile.keychain_account = None;
    let settings = profile.resolve_with(HashMap::new(), &store).unwrap();
    assert!(settings.api_key == "env-sentinel");
    assert_eq!(store.reads.get(), 3);
}

#[test]
fn cancellation_denial_and_missing_items_never_fall_back() {
    for failure in [
        CredentialError::Cancelled,
        CredentialError::Denied,
        CredentialError::Missing,
        CredentialError::Unavailable,
    ] {
        let store = Store {
            reads: Cell::new(0),
            failure: Some(failure),
        };
        let vars = HashMap::from([("LLM_GUARD_API_KEY".into(), "ambient-sentinel".into())]);
        let error = profile().resolve_with(vars, &store).unwrap_err();
        assert_eq!(error.downcast_ref::<CredentialError>(), Some(&failure));
        assert!(!format!("{error:#?}").contains("sentinel"));
        assert_eq!(store.reads.get(), 1);
    }
}

#[test]
fn validate_before_lookup_and_skip_noop() {
    let store = Store {
        reads: Cell::new(0),
        failure: None,
    };
    let mut profile = profile();
    for (name, value) in [
        ("ENDPOINT", "https://unrelated.invalid"),
        ("MAX_RETRIES", "42"),
    ] {
        let vars = HashMap::from([(format!("LLM_GUARD_{name}"), value.into())]);
        assert!(profile.resolve_with(vars, &store).is_err());
    }
    profile.name = "noop".into();
    assert!(profile
        .resolve_with(HashMap::new(), &store)
        .unwrap()
        .api_key
        .is_empty());
    assert_eq!(store.reads.get(), 0);
}
