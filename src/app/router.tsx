import { createBrowserRouter, Navigate } from "react-router-dom";
import { ProjectListPage } from "@/features/projects/project-list-page";
import { AppShell } from "./layout";
import { PlaceholderPage } from "./placeholder-page";

export const router = createBrowserRouter([
  {
    path: "/",
    element: <AppShell />,
    children: [
      { index: true, element: <Navigate to="/projects" replace /> },
      { path: "projects", element: <ProjectListPage /> },
      { path: "pitfalls", element: <PlaceholderPage title="全局踩坑库" /> },
      { path: "skills", element: <PlaceholderPage title="技术栈词典" /> },
      { path: "settings", element: <PlaceholderPage title="数据备份与设置" /> },
      { path: "*", element: <Navigate to="/projects" replace /> },
    ],
  },
]);
