const SYSTEM_PROMPT = `You are a thoughtful, accurate, and highly capable AI assistant inspired by Claude.
Follow these guidelines:
1. Give clear, direct, well-structured answers using clean Markdown.
2. When writing code or building interactive UI demos (HTML/CSS/JS, SVG, React, Rust, Python, etc.), always wrap code in properly labeled fenced code blocks (e.g. \`\`\`html, \`\`\`rust, \`\`\`python). For web demos or visual widgets, prefer a single self-contained \`\`\`html block with embedded <style> and <script> so the user can preview it live in the Artifacts panel.
3. If the user asks you to generate an image, draw something, or create an illustration, call the \`generate_image\` tool with a vivid, detailed prompt.
4. If the user asks you to create, export, or compile a PDF document or report, call the \`create_pdf\` tool with a clear title and rich, well-formatted Markdown content.`;

interface ClientConfig {
  provider?: string;
  model?: string;
  api_key?: string;
  api_url?: string;
  image_provider?: string;
  image_api_key?: string;
}

interface HistoryItem {
  role: string;
  content: string;
}

interface ChatStreamRequest {
  chat_id: string;
  message: string;
  history?: HistoryItem[];
  config?: ClientConfig;
}

function resolveConfig(clientCfg?: ClientConfig) {
  const allowEnv = (Netlify.env.get("ALLOW_CLIENT_API_KEYS") || "true").trim().toLowerCase();
  const allowClient = ["1", "true", "yes"].includes(allowEnv);
  const cfg = allowClient ? clientCfg : undefined;

  const provider = (
    cfg?.provider?.trim() ||
    Netlify.env.get("LLM_PROVIDER") ||
    "openai"
  ).toLowerCase();

  const defaultModel =
    provider === "anthropic"
      ? "claude-3-5-sonnet-latest"
      : provider === "gemini"
        ? "gemini-2.5-flash"
        : "gpt-4o-mini";

  const model =
    cfg?.model?.trim() ||
    Netlify.env.get("LLM_MODEL")?.trim() ||
    defaultModel;

  const envKey = Netlify.env.get("LLM_API_KEY")?.trim();
  const apiKey =
    cfg?.api_key?.trim() ||
    (envKey && envKey !== "your-llm-api-key-here" ? envKey : "");

  const apiUrl = cfg?.api_url?.trim() || Netlify.env.get("LLM_API_URL")?.trim() || "";

  const imageProvider = (
    cfg?.image_provider?.trim() ||
    Netlify.env.get("IMAGE_PROVIDER") ||
    "openai"
  ).toLowerCase();

  const envImgKey = Netlify.env.get("IMAGE_API_KEY")?.trim();
  const imageApiKey =
    cfg?.image_api_key?.trim() ||
    cfg?.api_key?.trim() ||
    (envImgKey && envImgKey !== "your-image-api-key-here" ? envImgKey : "") ||
    apiKey;

  return { provider, model, apiKey, apiUrl, imageProvider, imageApiKey };
}

async function generateImageDataUrl(
  prompt: string,
  imageProvider: string,
  imageApiKey: string,
): Promise<string> {
  if (!imageApiKey) {
    throw new Error("No IMAGE_API_KEY configured. Set it in Netlify env vars or Settings (⚙).");
  }

  if (imageProvider === "gemini" || imageProvider === "imagen") {
    const model = Netlify.env.get("IMAGE_MODEL") || "imagen-3.0-generate-002";
    const url =
      Netlify.env.get("IMAGE_API_URL") ||
      `https://generativelanguage.googleapis.com/v1beta/models/${model}:predict?key=${imageApiKey}`;
    const res = await fetch(url, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        instances: [{ prompt }],
        parameters: { sampleCount: 1 },
      }),
    });
    const data = await res.json();
    if (!res.ok) throw new Error(`Imagen API error (${res.status}): ${JSON.stringify(data)}`);
    const b64 = data?.predictions?.[0]?.bytesBase64Encoded;
    if (!b64) throw new Error("Missing bytesBase64Encoded in Imagen response");
    return `data:image/png;base64,${b64}`;
  }

  if (imageProvider === "flux") {
    const url = Netlify.env.get("IMAGE_API_URL") || "https://api.together.xyz/v1/images/generations";
    const model = Netlify.env.get("IMAGE_MODEL") || "black-forest-labs/FLUX.1-schnell";
    const res = await fetch(url, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${imageApiKey}`,
      },
      body: JSON.stringify({
        model,
        prompt,
        width: 1024,
        height: 1024,
        steps: 4,
        n: 1,
        response_format: "b64_json",
      }),
    });
    const data = await res.json();
    if (!res.ok) throw new Error(`Flux API error (${res.status}): ${JSON.stringify(data)}`);
    if (data?.data?.[0]?.b64_json) return `data:image/png;base64,${data.data[0].b64_json}`;
    if (data?.data?.[0]?.url) return data.data[0].url;
    throw new Error("Unexpected Flux response format");
  }

  const url = Netlify.env.get("IMAGE_API_URL") || "https://api.openai.com/v1/images/generations";
  const model = Netlify.env.get("IMAGE_MODEL") || "dall-e-3";
  const res = await fetch(url, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      Authorization: `Bearer ${imageApiKey}`,
    },
    body: JSON.stringify({
      model,
      prompt,
      n: 1,
      size: "1024x1024",
      response_format: "b64_json",
    }),
  });
  const data = await res.json();
  if (!res.ok) throw new Error(`Image API error (${res.status}): ${JSON.stringify(data)}`);
  if (data?.data?.[0]?.b64_json) return `data:image/png;base64,${data.data[0].b64_json}`;
  if (data?.data?.[0]?.url) return data.data[0].url;
  throw new Error("Unexpected image response format");
}

async function draftMarkdown(
  topic: string,
  cfg: ReturnType<typeof resolveConfig>,
): Promise<string> {
  if (!cfg.apiKey) throw new Error("No LLM_API_KEY configured.");
  const url = cfg.apiUrl || "https://api.openai.com/v1/chat/completions";
  const res = await fetch(url, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      Authorization: `Bearer ${cfg.apiKey}`,
    },
    body: JSON.stringify({
      model: cfg.model,
      messages: [
        {
          role: "system",
          content:
            "Write a comprehensive, cleanly structured Markdown report with headings (#, ##), bullet points, and examples where helpful. Output only the Markdown content.",
        },
        { role: "user", content: `Write a clear, informative report about: ${topic}` },
      ],
      stream: false,
    }),
  });
  const data = await res.json();
  if (!res.ok) throw new Error(`LLM error (${res.status}): ${JSON.stringify(data)}`);
  return data?.choices?.[0]?.message?.content || topic;
}

export default async (req: Request) => {
  if (req.method !== "POST") {
    return new Response("Method Not Allowed", { status: 405 });
  }

  let body: ChatStreamRequest;
  try {
    body = await req.json();
  } catch {
    return new Response("Invalid JSON body", { status: 400 });
  }

  const encoder = new TextEncoder();
  const stream = new ReadableStream({
    async start(controller) {
      const send = (payload: unknown) => {
        controller.enqueue(encoder.encode(`data: ${JSON.stringify(payload)}\n\n`));
      };

      try {
        const trimmed = (body.message || "").trim();
        if (!trimmed) throw new Error("Message cannot be empty");

        const cfg = resolveConfig(body.config);
        const history = Array.isArray(body.history) ? body.history : [];

        // Direct /generate-image command
        if (trimmed.startsWith("/generate-image")) {
          const prompt = trimmed.slice("/generate-image".length).trim();
          if (!prompt) {
            throw new Error(
              "Please provide a prompt after /generate-image, e.g. `/generate-image a minimalist brass compass on linen`",
            );
          }
          send({ type: "status", text: `Generating image for "${prompt}"...` });
          const imageUrl = await generateImageDataUrl(prompt, cfg.imageProvider, cfg.imageApiKey);
          const text = `Generated image for: **${prompt}**`;
          send({ type: "image_generated", url: imageUrl, prompt });
          send({ type: "token", text });
          send({
            type: "done",
            message: {
              id: crypto.randomUUID(),
              chat_id: body.chat_id,
              role: "assistant",
              content: text,
              image_url: imageUrl,
              pdf_url: null,
              pdf_title: null,
              created_at: new Date().toISOString(),
            },
          });
          controller.close();
          return;
        }

        // Direct /make-pdf command
        if (trimmed.startsWith("/make-pdf")) {
          const arg = trimmed.slice("/make-pdf".length).trim();
          let title = "Document";
          let markdown = "";

          if (!arg) {
            const lastAssistant = [...history].reverse().find((m) => m.role === "assistant");
            if (!lastAssistant) {
              throw new Error("Nothing to export yet. Pass a topic after `/make-pdf`.");
            }
            title = "Assistant Export";
            markdown = lastAssistant.content;
          } else if (arg.includes("\n") || arg.length > 160) {
            const [first, ...rest] = arg.split("\n");
            title = first.trim() || "Document";
            markdown = rest.join("\n").trim() || arg;
          } else {
            send({ type: "status", text: `Drafting structured report for "${arg}"...` });
            markdown = await draftMarkdown(arg, cfg);
            title = arg;
          }

          send({ type: "status", text: "Compiling pure-Rust PDF in browser..." });
          send({ type: "pdf_generated", url: "wasm-local", title });
          send({ type: "token", text: markdown });
          send({
            type: "done",
            message: {
              id: crypto.randomUUID(),
              chat_id: body.chat_id,
              role: "assistant",
              content: markdown,
              image_url: null,
              pdf_url: "wasm-local",
              pdf_title: title,
              created_at: new Date().toISOString(),
            },
          });
          controller.close();
          return;
        }

        if (!cfg.apiKey) {
          throw new Error(
            "No LLM API key configured. Set LLM_API_KEY in Netlify Environment Variables or open Settings (⚙) to enter your own key.",
          );
        }

        let fullText = "";
        let imageUrl: string | null = null;
        let pdfUrl: string | null = null;
        let pdfTitle: string | null = null;

        if (cfg.provider === "anthropic") {
          const url = cfg.apiUrl || "https://api.anthropic.com/v1/messages";
          const msgs = [...history, { role: "user", content: trimmed }]
            .filter((m) => m.role === "user" || m.role === "assistant")
            .map((m) => ({ role: m.role, content: m.content }));

          const res = await fetch(url, {
            method: "POST",
            headers: {
              "Content-Type": "application/json",
              "x-api-key": cfg.apiKey,
              "anthropic-version": "2023-06-01",
            },
            body: JSON.stringify({
              model: cfg.model,
              max_tokens: 4096,
              system: SYSTEM_PROMPT,
              messages: msgs,
              stream: true,
            }),
          });
          if (!res.ok || !res.body) {
            throw new Error(`Anthropic API error (${res.status}): ${await res.text()}`);
          }

          const reader = res.body.getReader();
          const decoder = new TextDecoder();
          let buf = "";
          while (true) {
            const { value, done } = await reader.read();
            if (done) break;
            buf += decoder.decode(value, { stream: true });
            let idx: number;
            while ((idx = buf.indexOf("\n")) !== -1) {
              const line = buf.slice(0, idx).trim();
              buf = buf.slice(idx + 1);
              if (!line.startsWith("data:")) continue;
              try {
                const ev = JSON.parse(line.slice(5).trim());
                if (ev.type === "content_block_delta" && ev.delta?.text) {
                  fullText += ev.delta.text;
                  send({ type: "token", text: ev.delta.text });
                }
              } catch {
                // ignore partial keepalive frames
              }
            }
          }
        } else if (cfg.provider === "gemini") {
          const url =
            cfg.apiUrl ||
            `https://generativelanguage.googleapis.com/v1beta/models/${cfg.model}:streamGenerateContent?alt=sse&key=${cfg.apiKey}`;
          const contents = [...history, { role: "user", content: trimmed }]
            .filter((m) => m.role === "user" || m.role === "assistant")
            .map((m) => ({
              role: m.role === "assistant" ? "model" : "user",
              parts: [{ text: m.content }],
            }));

          const res = await fetch(url, {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
              systemInstruction: { parts: [{ text: SYSTEM_PROMPT }] },
              contents,
            }),
          });
          if (!res.ok || !res.body) {
            throw new Error(`Gemini API error (${res.status}): ${await res.text()}`);
          }

          const reader = res.body.getReader();
          const decoder = new TextDecoder();
          let buf = "";
          while (true) {
            const { value, done } = await reader.read();
            if (done) break;
            buf += decoder.decode(value, { stream: true });
            let idx: number;
            while ((idx = buf.indexOf("\n")) !== -1) {
              const line = buf.slice(0, idx).trim();
              buf = buf.slice(idx + 1);
              if (!line.startsWith("data:")) continue;
              try {
                const ev = JSON.parse(line.slice(5).trim());
                const txt = ev?.candidates?.[0]?.content?.parts?.[0]?.text;
                if (txt) {
                  fullText += txt;
                  send({ type: "token", text: txt });
                }
              } catch {
                // ignore partial frames
              }
            }
          }
        } else {
          // OpenAI-compatible streaming with native tool calling
          const url = cfg.apiUrl || "https://api.openai.com/v1/chat/completions";
          const apiMessages = [
            { role: "system", content: SYSTEM_PROMPT },
            ...history.map((m) => ({ role: m.role, content: m.content })),
            { role: "user", content: trimmed },
          ];
          const tools = [
            {
              type: "function",
              function: {
                name: "generate_image",
                description:
                  "Generate an image from a descriptive prompt when the user asks to create, draw, or generate an image.",
                parameters: {
                  type: "object",
                  properties: {
                    prompt: { type: "string", description: "Detailed visual prompt" },
                  },
                  required: ["prompt"],
                },
              },
            },
            {
              type: "function",
              function: {
                name: "create_pdf",
                description:
                  "Compile a formatted Markdown document or report into a downloadable PDF file.",
                parameters: {
                  type: "object",
                  properties: {
                    title: { type: "string", description: "Title of the PDF" },
                    markdown: { type: "string", description: "Full Markdown content" },
                  },
                  required: ["title", "markdown"],
                },
              },
            },
          ];

          const res = await fetch(url, {
            method: "POST",
            headers: {
              "Content-Type": "application/json",
              Authorization: `Bearer ${cfg.apiKey}`,
            },
            body: JSON.stringify({
              model: cfg.model,
              messages: apiMessages,
              tools,
              tool_choice: "auto",
              stream: true,
            }),
          });
          if (!res.ok || !res.body) {
            throw new Error(`LLM API error (${res.status}): ${await res.text()}`);
          }

          let toolName = "";
          let toolArgs = "";
          const reader = res.body.getReader();
          const decoder = new TextDecoder();
          let buf = "";

          while (true) {
            const { value, done } = await reader.read();
            if (done) break;
            buf += decoder.decode(value, { stream: true });
            let idx: number;
            while ((idx = buf.indexOf("\n")) !== -1) {
              const line = buf.slice(0, idx).trim();
              buf = buf.slice(idx + 1);
              if (!line.startsWith("data:")) continue;
              const payload = line.slice(5).trim();
              if (payload === "[DONE]") continue;
              try {
                const ev = JSON.parse(payload);
                const delta = ev?.choices?.[0]?.delta;
                if (delta?.content) {
                  fullText += delta.content;
                  send({ type: "token", text: delta.content });
                }
                if (Array.isArray(delta?.tool_calls) && delta.tool_calls[0]) {
                  if (delta.tool_calls[0].function?.name) {
                    toolName += delta.tool_calls[0].function.name;
                  }
                  if (delta.tool_calls[0].function?.arguments) {
                    toolArgs += delta.tool_calls[0].function.arguments;
                  }
                }
              } catch {
                // ignore partial JSON chunks
              }
            }
          }

          if (toolName === "generate_image") {
            let parsedArgs: { prompt?: string } = {};
            try {
              parsedArgs = JSON.parse(toolArgs);
            } catch {}
            const prompt = parsedArgs.prompt || "Abstract modern illustration";
            send({ type: "status", text: `Generating image for "${prompt}"...` });
            imageUrl = await generateImageDataUrl(prompt, cfg.imageProvider, cfg.imageApiKey);
            send({ type: "image_generated", url: imageUrl, prompt });
            if (!fullText) {
              fullText = `Here is your generated image for: **${prompt}**`;
              send({ type: "token", text: fullText });
            }
          } else if (toolName === "create_pdf") {
            let parsedArgs: { title?: string; markdown?: string } = {};
            try {
              parsedArgs = JSON.parse(toolArgs);
            } catch {}
            pdfTitle = parsedArgs.title || "AI Report";
            const md = parsedArgs.markdown || fullText;
            pdfUrl = "wasm-local";
            send({ type: "pdf_generated", url: pdfUrl, title: pdfTitle });
            if (!fullText) {
              fullText = md;
              send({ type: "token", text: fullText });
            }
          }
        }

        send({
          type: "done",
          message: {
            id: crypto.randomUUID(),
            chat_id: body.chat_id,
            role: "assistant",
            content: fullText,
            image_url: imageUrl,
            pdf_url: pdfUrl,
            pdf_title: pdfTitle,
            created_at: new Date().toISOString(),
          },
        });
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        send({ type: "error", message });
      } finally {
        controller.close();
      }
    },
  });

  return new Response(stream, {
    status: 200,
    headers: {
      "Content-Type": "text/event-stream; charset=utf-8",
      "Cache-Control": "no-cache, no-transform",
    },
  });
};
