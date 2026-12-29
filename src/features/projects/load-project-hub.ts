let projectHub: Promise<typeof import("./project-hub-page").ProjectHubPage> | undefined;

export function loadProjectHub() {
  return (projectHub ??= import("./project-hub-page").then(({ ProjectHubPage }) => ProjectHubPage));
}
