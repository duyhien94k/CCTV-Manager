# Security Policy

## Reporting a Vulnerability

If you discover a security vulnerability in **CCTV Manager** (e.g., credential handling, LAN/Web App authentication bypass, MCP Bearer Token exposure, or command injection), please report it privately via GitHub Security Advisories instead of opening a public issue.

## Security Practices

- Camera credentials and cloud API keys are stored locally in the user's SQLite database and never transmitted to any telemetry server.
- Never commit real camera IPs, RTSP credentials, Telegram bot tokens, Gemini keys, or OpenAPI secrets into pull requests.
- External Driver Plugins run in user-configured local directories (`drivers/`) — only install plugins from trusted sources.
