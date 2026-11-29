import type { Metadata } from "next";

import CopilotProvider from "@/components/CopilotProvider";
import "./globals.css";

export const metadata: Metadata = {
  title: "Currency Intellect",
  description: "Currency agent with A2UI 1.0 views",
};

export default function RootLayout({
  children,
}: Readonly<{
  children: React.ReactNode;
}>) {
  return (
    <html lang="en">
      <body className={"antialiased"}>
        <CopilotProvider>{children}</CopilotProvider>
      </body>
    </html>
  );
}
