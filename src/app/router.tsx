import { createBrowserRouter, Navigate } from "react-router-dom";
import { KnowledgeBasePage } from "@/features/kb/knowledge-base-page";
import { GlobalPitfallsPage } from "@/features/pitfalls/global-pitfalls-page";
import { ProjectHubPage } from "@/features/projects/project-hub-page";
import { ProjectListPage } from "@/features/projects/project-list-page";
import { PromptsPage } from "@/features/prompts/prompts-page";
import { SettingsPage } from "@/features/settings/settings-page";
import { SkillsPage } from "@/features/skills/skills-page";
import { AppShell } from "./layout";

export const router = createBrowserRouter([
  {
    path: "/",
    element: <AppShell />,
    children: [
      { index: true, element: <Navigate to="/projects" replace /> },
      { path: "projects", element: <ProjectListPage /> },
      { path: "projects/:projectId", element: <ProjectHubPage /> },
      { path: "kb", element: <KnowledgeBasePage /> },
      { path: "prompts", element: <PromptsPage /> },
      { path: "pitfalls", element: <GlobalPitfallsPage /> },
      { path: "skills", element: <SkillsPage /> },
      { path: "settings", element: <SettingsPage /> },
      { path: "*", element: <Navigate to="/projects" replace /> },
    ],
  },
]);
