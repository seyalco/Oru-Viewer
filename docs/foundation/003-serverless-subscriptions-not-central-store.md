# 003 — Serverless Subscription Feeds (`oru-feed.json`), Not a Central Store

- **Status:** Accepted
- **Date:** 2026-12-08

## Decision

Oru Viewer includes no built-in marketplace, store, ad network, or payment rail. Content discovery and serialized updates work exclusively through user-added local `.oru` files and decentralized static `oru-feed.json` subscription URLs (with optional HTTP/SOCKS5 proxy support).

## Why

- Serialized novelists, educators, and documentation teams need an effortless way to push new chapters or corrections to readers—much like RSS or Clash subscription links—without running custom servers or surrendering revenue and editorial control to a central platform.
- A static `oru-feed.json` file alongside `.oru` builds can be hosted for free on GitHub Pages, GitHub Releases, Cloudflare R2/Pages, S3, or any static web host.
- Removing store, ad-tech, and blockchain/payment machinery keeps Oru Viewer fast, uncensorable, privacy-respecting, and maintainable by a lean open-source community. Creators who sell their books can use any storefront they choose and deliver either a `.oru` file or a private subscription URL.

## Rejected Alternatives

- **Centralized or federated marketplace & ad-revenue ledger inside the app:** Massive operational, legal, moderation, and anti-spam burden that distracts from building an exceptional reader.

## Consequences

- Subscription sync relies purely on standard HTTP/HTTPS (`ETag` / `Last-Modified`) plus mandatory `SHA-256` verification before atomic replacement.
- Built-in proxy configuration ensures readers in restricted network environments can reliably sync their subscribed feeds.
