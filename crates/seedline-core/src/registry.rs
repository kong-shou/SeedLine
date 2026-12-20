use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Result, SeedLineError};
use crate::event_store::atomic_write;
use crate::lock::{FileLock, DEFAULT_LOCK_TIMEOUT};
use crate::models::Registry;

pub const REGISTRY_ENV_VAR: &str = "SEEDLINE_REGISTRY_PATH";

pub fn default_registry_path() -> Result<PathBuf> {
    if let Some(override_path) = env::var_os(REGISTRY_ENV_VAR) {
        if !override_path.is_empty() {
            return Ok(PathBuf::from(override_path));
        }
    }

    #[cfg(windows)]
    {
        if let Some(appdata) = env::var_os("APPDATA") {
            if !appdata.is_empty() {
                return Ok(PathBuf::from(appdata).join("SeedLine").join("registry.json"));
            }
        }
        if let Some(profile) = env::var_os("USERPROFILE") {
            if !profile.is_empty() {
                return Ok(PathBuf::from(profile)
                    .join("AppData")
                    .join("Roaming")
                    .join("SeedLine")
                    .join("registry.json"));
            }
        }
        Err(SeedLineError::ConfigDirUnavailable)
    }

    #[cfg(not(windows))]
    {
        if let Some(xdg) = env::var_os("XDG_CONFIG_HOME") {
            if !xdg.is_empty() {
                return Ok(PathBuf::from(xdg).join("SeedLine").join("registry.json"));
            }
        }
        if let Some(home) = env::var_os("HOME") {
            if !home.is_empty() {
                return Ok(PathBuf::from(home)
                    .join(".config")
                    .join("SeedLine")
                    .join("registry.json"));
            }
        }
        Err(SeedLineError::ConfigDirUnavailable)
    }
}

#[derive(Debug, Clone)]
pub struct RegistryStore {
    path: PathBuf,
}

impl RegistryStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn default_store() -> Result<Self> {
        Ok(Self::new(default_registry_path()?))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn lock_path(&self) -> PathBuf {
        let mut name = self
            .path
            .file_name()
            .map(|n| n.to_os_string())
            .unwrap_or_else(|| "registry.json".into());
        name.push(".lock");
        self.path.with_file_name(name)
    }

    pub fn load(&self) -> Result<Registry> {
        let _guard = FileLock::acquire(&self.lock_path(), DEFAULT_LOCK_TIMEOUT)?;
        self.load_unlocked()
    }

    pub fn save(&self, registry: &Registry) -> Result<()> {
        let _guard = FileLock::acquire(&self.lock_path(), DEFAULT_LOCK_TIMEOUT)?;
        self.save_unlocked(registry)
    }

    pub fn update<F, R>(&self, f: F) -> Result<R>
    where
        F: FnOnce(&mut Registry) -> Result<R>,
    {
        let _guard = FileLock::acquire(&self.lock_path(), DEFAULT_LOCK_TIMEOUT)?;
        let mut registry = self.load_unlocked()?;
        let output = f(&mut registry)?;
        self.save_unlocked(&registry)?;
        Ok(output)
    }

    fn load_unlocked(&self) -> Result<Registry> {
        if !self.path.exists() {
            return Ok(Registry::default());
        }

        let content = fs::read_to_string(&self.path).map_err(|e| SeedLineError::io(&self.path, e))?;
        if content.trim().is_empty() {
            return Ok(Registry::default());
        }

        let registry: Registry =
            serde_json::from_str(&content).map_err(|e| SeedLineError::json(&self.path, e))?;
        Ok(registry)
    }

    fn save_unlocked(&self, registry: &Registry) -> Result<()> {
        let bytes =
            serde_json::to_vec_pretty(registry).map_err(|e| SeedLineError::json(&self.path, e))?;
        atomic_write(&self.path, &bytes)
    }
}
