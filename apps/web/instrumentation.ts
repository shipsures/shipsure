// Next.js calls `register` once when the server starts (decision 0031).
// Tracing runs only in the Node.js runtime; the module is loaded lazily so
// the edge bundle (the proxy) never includes the OpenTelemetry SDK.
export async function register(): Promise<void> {
  if (process.env.NEXT_RUNTIME !== "nodejs") return;
  const { startTracing } = await import("./lib/tracing");
  startTracing();
}
