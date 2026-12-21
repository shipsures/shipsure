import type { Metadata } from "next";
import type { ReactNode } from "react";

import { pageLocale } from "@/lib/request";
import "./styles.css";

export const metadata: Metadata = { title: "App" };

export default async function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang={await pageLocale()}>
      <body>{children}</body>
    </html>
  );
}
