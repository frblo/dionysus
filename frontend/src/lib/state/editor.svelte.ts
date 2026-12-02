class EditorState {
  /** Target position as a UTF-16 offset into the editor document. */
  targetPos = $state(0);
  scrollTick = $state(0);

  scrollToPos(pos: number) {
    this.targetPos = pos;
    this.scrollTick++;
  }
}

export const editor = new EditorState();
