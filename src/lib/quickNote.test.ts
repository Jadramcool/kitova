import { reactive } from "vue";
import { describe, expect, it } from "vitest";
import { snapshotQuickNoteStore } from "./quickNote";
import type { QuickNoteStore } from "../types/quickNote";

describe("quick note snapshots", () => {
  it("converts reactive proxies into cloneable plain JSON data", () => {
    const source: QuickNoteStore = reactive({
      version: 3,
      selectedId: "note-1",
      notes: [
        {
          id: "note-1",
          format: "markdown",
          title: "独立标题",
          text: "hello",
          images: ["data:image/png;base64,AAAA"],
          createdAt: 1,
          updatedAt: 2,
        },
      ],
    });

    const snapshot = snapshotQuickNoteStore(source);
    expect(snapshot).toEqual(source);
    expect(() => structuredClone(snapshot)).not.toThrow();
    expect(snapshot.notes).not.toBe(source.notes);
    expect(snapshot.notes[0].images).not.toBe(source.notes[0].images);
  });
});
