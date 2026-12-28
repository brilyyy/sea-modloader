/** Copies `text` and says on the button how it went. If the browser refuses, the text is selected, so that the keys still work. */
export async function copyFrom(button: HTMLElement, text: string) {
  const label = (button.dataset.label ??= button.textContent!)
  try {
    await navigator.clipboard.writeText(text)
    button.textContent = 'Copied'
  } catch {
    getSelection()?.selectAllChildren(button.closest('figure')!.querySelector('pre')!)
    button.textContent = 'Blocked. Text is selected'
  }
  setTimeout(() => (button.textContent = label), 2500)
}
