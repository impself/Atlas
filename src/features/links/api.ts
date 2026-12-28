import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type NoteLinkSourceType } from "@/bindings";
import { callIpc } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";

export function useReferencedNotes(sourceType: NoteLinkSourceType, sourceId: string) {
  return useQuery({
    queryKey: queryKeys.links.referenced(sourceType, sourceId),
    queryFn: () => callIpc(() => commands.listReferencedNotes(sourceType, sourceId)),
    enabled: sourceId !== "",
  });
}

export function useAddNoteReference() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({
      sourceType,
      sourceId,
      noteId,
    }: {
      sourceType: NoteLinkSourceType;
      sourceId: string;
      noteId: string;
    }) => callIpc(() => commands.addNoteReference(sourceType, sourceId, noteId)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.links.all });
    },
  });
}

export function useRemoveNoteReference() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({
      sourceType,
      sourceId,
      noteId,
    }: {
      sourceType: NoteLinkSourceType;
      sourceId: string;
      noteId: string;
    }) => callIpc(() => commands.removeNoteReference(sourceType, sourceId, noteId)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.links.all });
    },
  });
}

export function useNoteBacklinks(noteId: string) {
  return useQuery({
    queryKey: queryKeys.links.backlinks(noteId),
    queryFn: () => callIpc(() => commands.getNoteBacklinks(noteId)),
    enabled: noteId !== "",
  });
}

export function useDerivedNotesFromPitfall(pitfallId: string) {
  return useQuery({
    queryKey: queryKeys.links.derivedFromPitfall(pitfallId),
    queryFn: () => callIpc(() => commands.listDerivedNotesFromPitfall(pitfallId)),
    enabled: pitfallId !== "",
  });
}

export function useExtractNoteFromPitfall() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({
      pitfallId,
      targetFolderId,
      customTitle,
    }: {
      pitfallId: string;
      targetFolderId: string | null;
      customTitle: string | null;
    }) =>
      callIpc(() => commands.extractNoteFromPitfall(pitfallId, targetFolderId, customTitle)),
    onSuccess: (created) => {
      qc.setQueryData(queryKeys.kb.detail(created.id), created);
      void qc.invalidateQueries({ queryKey: queryKeys.kb.all });
      void qc.invalidateQueries({ queryKey: queryKeys.links.all });
      void qc.invalidateQueries({ queryKey: queryKeys.skills.all });
    },
  });
}
