//! API keys, one per provider, in the system keychain (macOS Keychain,
//! Windows Credential Manager). They are never written to settings.json,
//! never logged, and never sent back to the web pages: the settings page only
//! learns whether a key is saved and its last four characters (lib.rs).
//!
//! WILDLINGUIST_API_KEY, if set, is used instead (for development).

const SERVICE: &str = "WildLinguist";
pub const ENV_KEY: &str = "WILDLINGUIST_API_KEY";

fn entry(provider: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, provider).map_err(|e| format!("打不开系统钥匙串：{e}"))
}

fn from_env() -> Option<String> {
    std::env::var(ENV_KEY).ok().map(|k| k.trim().to_string()).filter(|k| !k.is_empty())
}

pub fn get(provider: &str) -> Option<String> {
    if let Some(key) = from_env() {
        return Some(key);
    }
    entry(provider).ok()?.get_password().ok().filter(|k| !k.is_empty())
}

pub fn set(provider: &str, key: &str) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("key 是空的。".into());
    }
    if key.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("key 里有空格或换行，可能复制多了，请重新复制。".into());
    }
    entry(provider)?
        .set_password(key)
        .map_err(|e| format!("key 存不进系统钥匙串：{e}"))
}

pub fn delete(provider: &str) -> Result<(), String> {
    match entry(provider)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("删不掉钥匙串里的 key：{e}")),
    }
}

pub fn from_environment() -> bool {
    from_env().is_some()
}
