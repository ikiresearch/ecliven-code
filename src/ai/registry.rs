use std::sync::Arc;

use crate::ai::anthropic::AnthropicProvider;
use crate::ai::cli_backend::ExternalCliProvider;
use crate::ai::ollama::OllamaProvider;
use crate::ai::openai::OpenAiCompatibleProvider;
use crate::ai::{AiError, LlmProvider};
use crate::config::{AppConfig, ProviderKind};

pub fn build_provider(config: &AppConfig) -> Result<Arc<dyn LlmProvider>, AiError> {
    let kind = config.active_provider;
    let settings = config.active_settings();

    match kind {
        ProviderKind::Anthropic => {
            let api_key = settings.api_key.clone().ok_or(AiError::MissingApiKey {
                provider: "anthropic",
                env_var: "ANTHROPIC_API_KEY",
            })?;
            Ok(Arc::new(AnthropicProvider::new(
                api_key,
                settings.base_url.clone(),
                settings.model.clone(),
            )
            .with_prompt_cache(config.prompt_cache)))
        }
        ProviderKind::OpenAi | ProviderKind::OpenRouter | ProviderKind::Gateway => {
            let api_key = settings.api_key.clone().ok_or(AiError::MissingApiKey {
                provider: kind.as_str(),
                env_var: kind.env_key_name().expect("API provider has a key variable"),
            })?;
            Ok(Arc::new(OpenAiCompatibleProvider::new(
                kind.as_str(),
                api_key,
                settings.base_url.clone(),
                settings.model.clone(),
                kind == ProviderKind::OpenRouter,
            )
            .with_prompt_cache(config.prompt_cache)))
        }
        ProviderKind::Ollama => Ok(Arc::new(OllamaProvider::new(
            settings.base_url.clone(),
            settings.model.clone(),
        ))),
        ProviderKind::CodexCli
        | ProviderKind::AgyCli
        | ProviderKind::ClaudeCli
        | ProviderKind::OpenCodeCli
        | ProviderKind::GeminiCli
        | ProviderKind::CustomCli => Ok(Arc::new(ExternalCliProvider::new(
            kind,
            settings.base_url.clone(),
            settings.model.clone(),
            config.workspace_dir.clone(),
        )
        .with_limits(config.cli_timeout_secs, config.sandbox_mode))),
    }
}
