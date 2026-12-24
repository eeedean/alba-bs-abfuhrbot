# ALBA-BS-Abfuhrbot

A Telegram bot for Braunschweig household collection dates. It answers commands and reminds a Telegram group to put out Wertstoff, residual waste, organic waste, and paper bins.

## Telegram commands

- `/termine` — next collection date for each bin.
- `/termine <fraction>` — next date for one bin. Use `wertstoff`, `restmuell`, `biomuell`, or `papier`.
- `/hilfe` or `/start` — list supported commands.

Replies and reminders are in German. The bot responds only in the configured group and ignores private chats and other groups.

## Calendar and reminders

The bot uses ALBA Braunschweig's address lookup to download its annual iCalendar (ICS) export. ALBA does not provide a permanent subscription feed. The bot refreshes the calendar before reminders and reports retrieval or parsing failures instead of treating them as an empty calendar.

By default, it sends a reminder at 17:00 and 22:00 `Europe/Berlin` time when at least one bin is collected the next day. By default, it also sends a preview on Sundays at 17:00 for collections from Monday through Sunday of the upcoming week, if there are any. The weekly preview's day and time are configured independently from the daily reminders. A Monday collection can therefore appear in both the weekly preview and the regular next-day reminder. Reminder state is stored persistently to avoid duplicates after restarts.

## Setup and configuration

1. Create a Telegram bot with BotFather and add it to the target group.
2. Copy `deploy/server/docker-compose.yaml` and `deploy/server/.env.example` to a persistent deployment directory. Create `.env` beside the Compose file and set the bot token, the group's numeric chat ID, `ALBA_STREET`, and `ALBA_HOUSE_NUMBER`.
3. Start the service with `docker compose up -d`.

The real `.env` contains secrets and the home address. Keep the deployment directory outside the source checkout; never commit `.env` or include it in a container image. The Compose service publishes no ports and uses outbound HTTPS with Telegram long polling.

Optional settings are `REMINDER_TIMES` (default `17:00,22:00`), `WEEKLY_REMINDER_DAY` (default `SUNDAY`; accepts `MONDAY` through `SUNDAY`), `WEEKLY_REMINDER_TIME` (default `17:00`, in `HH:MM` format), `TIME_ZONE` (default `Europe/Berlin`), `STATE_PATH` (set by the Compose example), and `IMAGE_TAG` (default `0.1.1`). The weekly preview settings are independent from `REMINDER_TIMES`. Missing or invalid settings are all reported before the service exits. See `.env.example` for the complete configuration.

## Development

This project uses Nix flakes pinned to `nixos-unstable`.

```sh
nix develop path:.
nix run path:.#abfuhrbot
nix run path:.#calendar-preview
nix run path:.#format
nix flake check path:.
```

The bot and calendar preview need the required environment variables. `nix flake check path:.` runs the Rust tests and formatting check.

## Container images

GitHub Actions checks the flake on `linux/amd64` and `linux/arm64`. A version tag such as `v0.1.1` builds both architectures and publishes a multi-platform image to GHCR under the version and `latest` tags. The first push creates the GHCR package as private; switch its visibility to public once in the GitHub package settings.
