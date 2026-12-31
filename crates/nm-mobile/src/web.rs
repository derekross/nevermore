//! Your web of trust as a picture, for the phone to draw. As JSON, like the
//! desktop's: see [`nm_view::constellation`].

use nm_core::nostr_sdk::prelude::*;

use crate::{Mobile, MobileError, failed};

#[uniffi::export(async_runtime = "tokio")]
impl Mobile {
    /// Who is drawn and where. `include` ("" for nobody) is drawn whoever
    /// else is.
    pub async fn web_of_trust(&self, include: String) -> String {
        nm_view::constellation::sky(&self.core, PublicKey::parse(&include).ok()).await.to_string()
    }

    /// Where one person stands in it, and who you follow that follows them.
    pub async fn web_standing(&self, pubkey: String) -> Result<String, MobileError> {
        let pk = PublicKey::parse(&pubkey).map_err(failed)?;
        nm_view::constellation::standing(&self.core, &pk).await.map(|v| v.to_string()).map_err(MobileError::Failed)
    }

    /// What the last refresh changed, or "null".
    pub async fn web_changes(&self) -> String {
        nm_view::constellation::changes(&self.core).await.to_string()
    }

    /// Published rankings a column can show.
    pub async fn published_rankings(&self) -> String {
        nm_view::published::list(&self.core).await.to_string()
    }

    /// Read one that was picked; the list again, without it if it's incomplete.
    pub async fn pick_ranking(&self, id: String) -> String {
        nm_view::published::pick(&self.core, &id).await.to_string()
    }

    /// People in it with a name like this.
    pub async fn web_find(&self, name: String) -> String {
        nm_view::constellation::find(&self.core, &name).await.to_string()
    }
}
