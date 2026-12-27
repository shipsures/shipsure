import type { Metadata } from "next";
import { headers } from "next/headers";
import type { ReactNode } from "react";

import { pickLocale } from "@/lib/i18n";
import "./globals.css";

export const metadata: Metadata = { title: "Shipsure" };

export default async function RootLayout({ children }: { children: ReactNode }) {
  const locale = pickLocale((await headers()).get("accept-language"));
  return (
    <html lang={locale}>
      <body className="min-h-screen bg-fjord font-sans text-ink antialiased">{children}</body>
    </html>
  );
}
