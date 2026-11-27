export default async () => {
  const llmKey = (Netlify.env.get("LLM_API_KEY") || "").trim();
  const imgKey = (Netlify.env.get("IMAGE_API_KEY") || "").trim();
  const allowEnv = (Netlify.env.get("ALLOW_CLIENT_API_KEYS") || "true").trim().toLowerCase();
  const defaultProvider = (Netlify.env.get("LLM_PROVIDER") || "openai").trim().toLowerCase();

  const fallbackModel =
    defaultProvider === "anthropic"
      ? "claude-3-5-sonnet-latest"
      : defaultProvider === "gemini"
        ? "gemini-2.5-flash"
        : "gpt-4o-mini";

  const defaultModel = (Netlify.env.get("LLM_MODEL") || "").trim() || fallbackModel;
  const serverLlmConfigured = llmKey.length > 0 && llmKey !== "your-llm-api-key-here";
  const serverImageConfigured =
    (imgKey.length > 0 && imgKey !== "your-image-api-key-here") || serverLlmConfigured;

  return new Response(
    JSON.stringify({
      server_llm_configured: serverLlmConfigured,
      server_image_configured: serverImageConfigured,
      allow_client_keys: ["1", "true", "yes"].includes(allowEnv),
      default_provider: defaultProvider,
      default_model: defaultModel,
    }),
    {
      status: 200,
      headers: { "Content-Type": "application/json" },
    },
  );
};
