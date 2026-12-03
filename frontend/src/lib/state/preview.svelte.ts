import init, { generate_html } from "$lib/converter/pkg/converter";

export const converterReady = init();

class PreviewState {
  html = $state("");
  source = $state("");
  /** Target position as a UTF-16 offset into the editor document. */
  targetPos = $state(0);
  scrollTick = $state(0);
  scrollBehavior: ScrollLogicalPosition = $state("nearest");

  generatePreview = async (script: string) => {
    await converterReady;
    this.html = generate_html(script);
    this.source = script;
  };

  reset = () => {
    this.html = "";
    this.source = "";
    this.targetPos = 0;
    this.scrollTick = 0;
    this.scrollBehavior = "nearest";
  };

  scrollToPos = (pos: number) => {
    this.targetPos = pos;
    this.scrollTick++;
    this.scrollBehavior = "nearest";
  };

  jumpToPos = (pos: number) => {
    this.targetPos = pos;
    this.scrollTick++;
    this.scrollBehavior = "start";
  };
}

export const preview = new PreviewState();
