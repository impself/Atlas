import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  commands,
  type CreateKbFolderInput,
  type CreateKbNoteInput,
  type KbNoteFilter,
  type UpdateKbFolderInput,
  type UpdateKbNoteInput,
} from "@/bindings";
import { callIpc } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";

export function useKbFolders() {
  return useQuery({
    queryKey: queryKeys.kb.folders(),
    queryFn: () => callIpc(() => commands.listKbFolders()),
  });
}

export function useCreateKbFolder() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateKbFolderInput) => callIpc(() => commands.createKbFolder(input)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.kb.folders() });
    },
  });
}

export function useUpdateKbFolder() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: UpdateKbFolderInput }) =>
      callIpc(() => commands.updateKbFolder(id, input)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.kb.all });
    },
  });
}

export function useDeleteKbFolder() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => callIpc(() => commands.deleteKbFolder(id)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.kb.folders() });
    },
  });
}

export function useKbNotes(filter: KbNoteFilter) {
  return useQuery({
    queryKey: queryKeys.kb.notes(filter),
    queryFn: () => callIpc(() => commands.listKbNotes(filter)),
  });
}

export function useKbNoteDetail(id: string) {
  return useQuery({
    queryKey: queryKeys.kb.detail(id),
    queryFn: () => callIpc(() => commands.getKbNote(id)),
    enabled: id !== "",
  });
}

export function useCreateKbNote() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateKbNoteInput) => callIpc(() => commands.createKbNote(input)),
    onSuccess: (created) => {
      qc.setQueryData(queryKeys.kb.detail(created.id), created);
      void qc.invalidateQueries({ queryKey: queryKeys.kb.all });
      void qc.invalidateQueries({ queryKey: queryKeys.skills.all });
    },
  });
}

export function useUpdateKbNote() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: UpdateKbNoteInput }) =>
      callIpc(() => commands.updateKbNote(id, input)),
    onSuccess: (updated) => {
      qc.setQueryData(queryKeys.kb.detail(updated.id), updated);
      void qc.invalidateQueries({ queryKey: ["kb", "notes"] });
      void qc.invalidateQueries({ queryKey: queryKeys.skills.all });
    },
  });
}

export function useDeleteKbNote() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => callIpc(() => commands.deleteKbNote(id)),
    onSuccess: (_, id) => {
      qc.removeQueries({ queryKey: queryKeys.kb.detail(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.kb.all });
      void qc.invalidateQueries({ queryKey: queryKeys.skills.all });
    },
  });
}

export function useMarkKbNoteAccessed() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => callIpc(() => commands.markKbNoteAccessed(id)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ["kb", "notes"] });
    },
  });
}

export function useImportKbMarkdownFile() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({
      filePath,
      targetFolderId,
    }: {
      filePath: string;
      targetFolderId: string | null;
    }) => callIpc(() => commands.importKbMarkdownFile(filePath, targetFolderId)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.kb.all });
    },
  });
}

export function useImportKbMarkdownDir() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({
      dirPath,
      targetFolderId,
    }: {
      dirPath: string;
      targetFolderId: string | null;
    }) => callIpc(() => commands.importKbMarkdownDir(dirPath, targetFolderId)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.kb.all });
    },
  });
}

export function exportKbNoteMarkdown(
  noteId: string,
  destPath: string,
  includeAssets: boolean,
) {
  return callIpc(() => commands.exportKbNoteMarkdown(noteId, destPath, includeAssets));
}

export function exportKbFolderMarkdown(folderId: string | null, destDir: string) {
  return callIpc(() => commands.exportKbFolderMarkdown(folderId, destDir));
}
