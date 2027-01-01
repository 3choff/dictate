# Cerebras rewriting

Select **Cerebras Inkling 2 Small** in Settings → Rewrite and save a Cerebras API key. The key uses the existing secure credential storage on macOS and Windows and is excluded from settings backups.

Requests POST JSON to `https://api.cerebras.ai/v1/chat/completions` with Bearer authentication, model `inkling-2-small`, `reasoning_effort: low` and `reasoning_format: parsed` to separate reasoning from the final answer, `max_completion_tokens: 1024`, and separate system instructions and user text. Only final answer content is inserted. Empty or explicitly truncated responses produce an error. Existing friendly API error handling applies.

The model is a limited preview and access depends on the user's Cerebras account. Diagnostic requests reproduced commentary inside final content with reasoning disabled. Low reasoning with parsed output returned separate reasoning and a clean final answer. The shared rewrite prompts are unchanged.

Gemini 3.5 Flash Lite is the default for new settings and resets. Saved Mercury 2 and Mercury 3 selections migrate to this default, including imported backups. Other saved model selections are preserved. Retired Inception credential names remain readable internally to keep existing vaults valid. The Inception endpoint and selectable models are removed.

References

- https://inference-docs.cerebras.ai/models/inkling-2-small
- https://inference-docs.cerebras.ai/api-reference/chat-completions
- https://inference-docs.cerebras.ai/capabilities/reasoning

## NVIDIA NIM alternative

NVIDIA NIM Inkling 2 Mini is a separate rewrite selection with its own NVIDIA API key in secure storage. Cerebras remains available. It uses the same shared prompt, with POST `https://integrate.api.nvidia.com/v1/chat/completions`, model `thinkingmachines/inkling-2-mini`, `reasoning_effort: low`, `max_tokens: 1024`, and `stream: false`. NVIDIA returns reasoning separately in `reasoning_content`. Only `content` is inserted. The Cerebras-specific `reasoning_format` is omitted. Settings backups preserve either selection without including credentials.

Reference: https://build.nvidia.com/thinkingmachines/inkling-2-mini/apireference
