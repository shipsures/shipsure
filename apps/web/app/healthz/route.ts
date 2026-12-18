// Liveness for the load balancer and the container health check. Public by
// design: it reveals nothing and changes nothing.
export const dynamic = "force-dynamic";

export function GET() {
  return Response.json({ status: "ok" }, { headers: { "cache-control": "no-store" } });
}
