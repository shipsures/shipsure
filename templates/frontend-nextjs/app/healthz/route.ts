// Liveness of the frontend server itself (the backend has its own /healthz,
// reached through the rewrite as /api is).
export const dynamic = "force-dynamic";

export function GET() {
  return Response.json({ status: "ok" });
}
