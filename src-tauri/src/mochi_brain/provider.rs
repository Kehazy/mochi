//! Mochi Brain vu comme n'importe quel fournisseur : les agents ne font pas la différence.

use super::Brain;
use crate::providers::{Block, ChatRequest, Completion, DeltaSink, ModelInfo, Provider, ProviderError};
use async_trait::async_trait;
use std::sync::Arc;

pub struct MochiBrainProvider {
    pub brain: Arc<Brain>,
}

#[async_trait]
impl Provider for MochiBrainProvider {
    async fn stream(&self, req: &ChatRequest, on_delta: DeltaSink<'_>) -> Result<Completion, ProviderError> {
        let (loaded, _guard) = loop {
            self.brain.wake(&req.model).await?;
            // Remplacé entre-temps par le modèle d'un autre agent : on le recharge.
            if let Ok(b) = self.brain.borrow(&req.model) {
                break b;
            }
        };
        let manifest = loaded.package.manifest.as_ref();
        if !manifest.is_some_and(|m| m.images) && req.messages.iter().flat_map(|m| &m.blocks).any(Block::has_image) {
            // Reconnu par `refuses_images` : la boucle recommence sans les images et le dit à l'utilisateur.
            return Err(ProviderError::Api { status: 400, message: tr!("ce modèle ne lit pas les images (image)", "this model does not read images").into() });
        }
        let result = if manifest.is_some_and(|m| m.tools) {
            loaded.engine.generate(req, on_delta).await
        } else {
            loaded.engine.generate(&ChatRequest { tools: vec![], ..req.clone() }, on_delta).await
        };
        self.brain.note(result.as_ref().err().map(ToString::to_string));
        result
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError> {
        self.brain.list().map_err(|e| ProviderError::NotConfigured(e.to_string()))
    }
}
