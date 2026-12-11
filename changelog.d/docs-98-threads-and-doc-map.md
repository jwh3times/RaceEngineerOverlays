### Changed

- `docs/ARCHITECTURE.md` names the five threads `reo-app` runs of its own: the main thread, which runs the tray icon and polls the settings files, the service, the render thread, the session-YAML parser and the log writer, all below normal priority. Its `reo-ui` row says the style table carries the theme in use, and that placement and the layout file belong to `reo-overlay` and `reo-app` (#98)
- The doc map in `docs/agents/docs.md` sends a change to a shipped data file under `data/` to `README.md`, `AGENTS.md` and `docs/ARCHITECTURE.md`, and a dependency put to a new use to `docs/agents/dependabot.md`, whose list of where each dependency is used now matches the code (#98)
