import { createBrowserRouter, Navigate } from "react-router-dom";
import { loadProjectHub } from "@/features/projects/load-project-hub";
import { ProjectListPage } from "@/features/projects/project-list-page";
import { AppShell } from "./layout";

export const router = createBrowserRouter([
  {
    path: "/",
    element: <AppShell />,
    children: [
      { index: true, element: <Navigate to="/projects" replace /> },
      { path: "projects", element: <ProjectListPage /> },
      {
        path: "projects/:projectId",
        lazy: {
          Component: loadProjectHub,
        },
      },
      {
        path: "reading",
        lazy: {
          Component: async () => (await import("@/features/reading/reading-home-page")).ReadingHomePage,
        },
      },
      {
        path: "reading/:articleId",
        lazy: {
          Component: async () => (await import("@/features/reading/article-reader-page")).ArticleReaderPage,
        },
      },
      {
        path: "reading-notes",
        lazy: {
          Component: async () => (await import("@/features/reading/reading-notes-page")).ReadingNotesPage,
        },
      },
      {
        path: "topics",
        lazy: {
          Component: async () => (await import("@/features/topics/topics-page")).TopicsPage,
        },
      },
      {
        path: "topics/:topicId",
        lazy: {
          Component: async () => (await import("@/features/topics/topics-page")).TopicsPage,
        },
      },
      {
        path: "profile",
        lazy: {
          Component: async () => (await import("@/features/profile/profile-page")).ProfilePage,
        },
      },
      {
        path: "research",
        lazy: {
          Component: async () => (await import("@/features/research/research-page")).ResearchPage,
        },
      },
      {
        path: "kb",
        lazy: {
          Component: async () => (await import("@/features/kb/knowledge-base-page")).KnowledgeBasePage,
        },
      },
      {
        path: "prompts",
        lazy: {
          Component: async () => (await import("@/features/prompts/prompts-page")).PromptsPage,
        },
      },
      {
        path: "pitfalls",
        lazy: {
          Component: async () => (await import("@/features/pitfalls/global-pitfalls-page")).GlobalPitfallsPage,
        },
      },
      {
        path: "skills",
        lazy: {
          Component: async () => (await import("@/features/skills/skills-page")).SkillsPage,
        },
      },
      {
        path: "settings",
        lazy: {
          Component: async () => (await import("@/features/settings/settings-page")).SettingsPage,
        },
      },
      {
        path: "career",
        lazy: {
          Component: async () => (await import("@/features/career/career-page")).CareerPage,
        },
      },
      { path: "*", element: <Navigate to="/projects" replace /> },
    ],
  },
]);
