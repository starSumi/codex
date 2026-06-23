use std::path::PathBuf;

use codex_extension_api::ExtensionData;
use codex_extension_api::ToolContributor;
use codex_login::AuthCredentialsStoreMode;
use codex_login::AuthKeyringBackendKind;
use codex_login::AuthManager;
use codex_model_provider_info::ModelProviderInfo;
use codex_utils_absolute_path::AbsolutePathBuf;
use pretty_assertions::assert_eq;

use super::ImageGenerationExtension;
use super::ImageGenerationExtensionConfig;
use crate::IMAGE_GEN_NAMESPACE;
use crate::IMAGEGEN_TOOL_NAME;

#[tokio::test]
async fn contributes_tool_for_provider_authenticated_openai_backend() {
    let auth_manager = AuthManager::shared(
        PathBuf::from("non-existent"),
        /*enable_codex_api_key_env*/ false,
        AuthCredentialsStoreMode::Ephemeral,
        /*forced_chatgpt_workspace_id*/ None,
        /*chatgpt_base_url*/ None,
        AuthKeyringBackendKind::default(),
        /*auth_route_config*/ None,
    )
    .await;
    let extension = ImageGenerationExtension { auth_manager };
    let thread_store = ExtensionData::new("thread");
    let mut provider = ModelProviderInfo::create_openai_provider(/*base_url*/ None);
    provider.requires_openai_auth = false;
    thread_store.insert(ImageGenerationExtensionConfig {
        available: true,
        provider,
        codex_home: AbsolutePathBuf::from_absolute_path("/tmp/codex-image-generation-test")
            .expect("test CODEX_HOME should be absolute"),
    });

    let tool_names = extension
        .tools(&ExtensionData::new("session"), &thread_store)
        .into_iter()
        .map(|tool| tool.tool_name())
        .collect::<Vec<_>>();

    assert_eq!(
        tool_names,
        vec![codex_tools::ToolName::namespaced(
            IMAGE_GEN_NAMESPACE,
            IMAGEGEN_TOOL_NAME,
        )]
    );
}
