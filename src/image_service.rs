use anyhow::{anyhow, Context, Result};
use base64::Engine;
use reqwest::Client;
use serde_json::json;
use std::path::Path;
use uuid::Uuid;

/// Generates an image using OpenAI-compatible (DALL-E 3), Flux (Together/BFL),
/// or Google Gemini Imagen REST endpoints, saves it locally under `data/media/`,
/// and returns its public route `/api/media/<filename>`.
pub async fn generate_and_save_image(
    client: &Client,
    prompt: &str,
    size: &str,
    provider_override: Option<&str>,
    api_key_override: Option<&str>,
) -> Result<String> {
    let provider = provider_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| std::env::var("IMAGE_PROVIDER").unwrap_or_else(|_| "openai".to_string()))
        .to_lowercase();

    let api_key = api_key_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            std::env::var("IMAGE_API_KEY")
                .ok()
                .filter(|s| !s.trim().is_empty() && s != "your-image-api-key-here")
        })
        .or_else(|| {
            std::env::var("LLM_API_KEY")
                .ok()
                .filter(|s| !s.trim().is_empty() && s != "your-llm-api-key-here")
        })
        .context("No IMAGE_API_KEY configured. Set it in .env or open Settings in the web UI.")?;

    let image_bytes = match provider.as_str() {
        "gemini" | "imagen" => generate_via_gemini_imagen(client, &api_key, prompt).await?,
        "flux" => generate_via_flux_compatible(client, &api_key, prompt).await?,
        _ => generate_via_openai_compatible(client, &api_key, prompt, size).await?,
    };

    let media_dir = Path::new("data/media");
    tokio::fs::create_dir_all(media_dir).await?;
    let filename = format!("{}.png", Uuid::new_v4());
    let file_path = media_dir.join(&filename);
    tokio::fs::write(&file_path, image_bytes).await?;

    Ok(format!("/api/media/{}", filename))
}

async fn generate_via_openai_compatible(
    client: &Client,
    api_key: &str,
    prompt: &str,
    size: &str,
) -> Result<Vec<u8>> {
    let url = std::env::var("IMAGE_API_URL")
        .unwrap_or_else(|_| "https://api.openai.com/v1/images/generations".to_string());
    let model = std::env::var("IMAGE_MODEL").unwrap_or_else(|_| "dall-e-3".to_string());

    let body = json!({
        "model": model,
        "prompt": prompt,
        "n": 1,
        "size": size,
        "response_format": "b64_json"
    });

    let resp = client
        .post(&url)
        .bearer_auth(api_key)
        .json(&body)
        .send()
        .await
        .context("Failed to send OpenAI image generation request")?;

    let status = resp.status();
    let val: serde_json::Value = resp.json().await?;
    if !status.is_success() {
        return Err(anyhow!("Image API error ({}): {}", status, val));
    }

    if let Some(b64) = val["data"][0]["b64_json"].as_str() {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .context("Failed to decode base64 image payload")?;
        return Ok(bytes);
    }

    if let Some(img_url) = val["data"][0]["url"].as_str() {
        let downloaded = client.get(img_url).send().await?.bytes().await?;
        return Ok(downloaded.to_vec());
    }

    Err(anyhow!("Unexpected image response format: {}", val))
}

async fn generate_via_flux_compatible(
    client: &Client,
    api_key: &str,
    prompt: &str,
) -> Result<Vec<u8>> {
    let url = std::env::var("IMAGE_API_URL")
        .unwrap_or_else(|_| "https://api.together.xyz/v1/images/generations".to_string());
    let model = std::env::var("IMAGE_MODEL")
        .unwrap_or_else(|_| "black-forest-labs/FLUX.1-schnell".to_string());

    let body = json!({
        "model": model,
        "prompt": prompt,
        "width": 1024,
        "height": 1024,
        "steps": 4,
        "n": 1,
        "response_format": "b64_json"
    });

    let resp = client
        .post(&url)
        .bearer_auth(api_key)
        .json(&body)
        .send()
        .await?;

    let status = resp.status();
    let val: serde_json::Value = resp.json().await?;
    if !status.is_success() {
        return Err(anyhow!("Flux Image API error ({}): {}", status, val));
    }

    if let Some(b64) = val["data"][0]["b64_json"].as_str() {
        return Ok(base64::engine::general_purpose::STANDARD.decode(b64)?);
    }
    if let Some(img_url) = val["data"][0]["url"].as_str() {
        return Ok(client.get(img_url).send().await?.bytes().await?.to_vec());
    }
    Err(anyhow!("Unexpected Flux response format: {}", val))
}

async fn generate_via_gemini_imagen(
    client: &Client,
    api_key: &str,
    prompt: &str,
) -> Result<Vec<u8>> {
    let model = std::env::var("IMAGE_MODEL")
        .unwrap_or_else(|_| "imagen-3.0-generate-002".to_string());
    let url = std::env::var("IMAGE_API_URL").unwrap_or_else(|_| {
        format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:predict?key={}",
            model, api_key
        )
    });

    let body = json!({
        "instances": [{ "prompt": prompt }],
        "parameters": { "sampleCount": 1 }
    });

    let resp = client.post(&url).json(&body).send().await?;
    let status = resp.status();
    let val: serde_json::Value = resp.json().await?;
    if !status.is_success() {
        return Err(anyhow!("Gemini Imagen API error ({}): {}", status, val));
    }

    let b64 = val["predictions"][0]["bytesBase64Encoded"]
        .as_str()
        .ok_or_else(|| anyhow!("Missing bytesBase64Encoded in Imagen response: {}", val))?;

    Ok(base64::engine::general_purpose::STANDARD.decode(b64)?)
}
