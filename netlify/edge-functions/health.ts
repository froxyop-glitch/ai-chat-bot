export default async () => {
  return new Response(
    JSON.stringify({
      status: "ok",
      service: "rust-ai-chatbot",
      runtime: "netlify-edge",
    }),
    {
      status: 200,
      headers: { "Content-Type": "application/json" },
    },
  );
};
