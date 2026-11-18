use std::sync::{Arc, Mutex};

use steamworks::{Client, ItemState, PublishedFileId};

pub const APP_ID: u32 = 108600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    Waiting,
    Downloading { done: u64, total: u64 },
    Installed { path: String },
    Removed,
    Failed(String),
}

pub struct SteamClient {
    client: Client,
    phase: Arc<Mutex<Option<Phase>>>,
    active: Mutex<Option<u64>>,
}

impl SteamClient {
    pub fn init() -> Result<Self, String> {
        Client::init_app(APP_ID)
            .map(|client| Self {
                client,
                phase: Arc::new(Mutex::new(None)),
                active: Mutex::new(None),
            })
            .map_err(|error| error.to_string())
    }

    pub fn start(&self, id: u64) {
        let item = PublishedFileId(id);
        let state = self.client.ugc().item_state(item);
        if state.contains(ItemState::INSTALLED)
            && !state.contains(ItemState::NEEDS_UPDATE)
            && let Some(info) = self.client.ugc().item_install_info(item)
        {
            if let Ok(mut active) = self.active.lock() {
                *active = Some(id);
            }
            self.set(Phase::Installed { path: info.folder });
            return;
        }
        if let Ok(mut active) = self.active.lock() {
            *active = Some(id);
        }
        self.set(Phase::Waiting);
        let client = self.client.clone();
        let phase = self.phase.clone();
        self.client.ugc().subscribe_item(item, move |result| {
            if let Err(error) = result {
                set_phase(&phase, Phase::Failed(error.to_string()));
                return;
            }
            if !client.ugc().download_item(item, true) {
                set_phase(&phase, Phase::Failed("Steam refused the download".to_owned()));
            }
        });
    }

    pub fn unsubscribe(&self, id: u64) {
        self.set(Phase::Waiting);
        let phase = self.phase.clone();
        self.client.ugc().unsubscribe_item(PublishedFileId(id), move |result| match result {
            Ok(()) => set_phase(&phase, Phase::Removed),
            Err(error) => set_phase(&phase, Phase::Failed(error.to_string())),
        });
    }

    pub fn pump(&self) {
        self.client.run_callbacks();
        let current = self.phase.lock().ok().and_then(|phase| phase.clone());
        if matches!(current, Some(Phase::Installed { .. } | Phase::Removed | Phase::Failed(_))) {
            return;
        }
        let Some(id) = self.active.lock().ok().and_then(|active| *active) else {
            return;
        };
        let item = PublishedFileId(id);
        let state = self.client.ugc().item_state(item);
        if state.contains(ItemState::INSTALLED)
            && !state.contains(ItemState::NEEDS_UPDATE)
            && let Some(info) = self.client.ugc().item_install_info(item)
        {
            self.set(Phase::Installed { path: info.folder });
            return;
        }
        if let Some((done, total)) = self.client.ugc().item_download_info(item)
            && total > 0
        {
            self.set(Phase::Downloading { done, total });
            return;
        }
        if state.contains(ItemState::DOWNLOADING) || state.contains(ItemState::DOWNLOAD_PENDING) {
            self.set(Phase::Downloading { done: 0, total: 0 });
        }
    }

    #[must_use]
    pub fn phase(&self) -> Option<Phase> {
        self.phase.lock().ok().and_then(|phase| phase.clone())
    }

    #[must_use]
    pub fn state(&self, id: u64) -> ItemState {
        self.client.ugc().item_state(PublishedFileId(id))
    }

    #[must_use]
    pub fn subscribed(&self, id: u64) -> bool {
        self.client.ugc().subscribed_items(true).contains(&PublishedFileId(id))
    }

    #[must_use]
    pub fn install_path(&self, id: u64) -> Option<String> {
        self.client.ugc().item_install_info(PublishedFileId(id)).map(|info| info.folder)
    }

    fn set(&self, phase: Phase) {
        set_phase(&self.phase, phase);
    }
}

fn set_phase(phase: &Arc<Mutex<Option<Phase>>>, value: Phase) {
    if let Ok(mut phase) = phase.lock() {
        *phase = Some(value);
    }
}
