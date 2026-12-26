import { RELEASE } from '@/lib/site'
import { Section } from './section'

export function Install() {
  return (
    <Section
      id="install"
      name="Install"
      title="Install"
      stretch={66}
      size={33}
      about={
        <>
          <p>Sea works with one build of <code>FL_2027.exe</code>, the one with 461,007,872 bytes.</p>
          <a href="/docs/install">Full instructions</a>
        </>
      }
    >
      <div className="demo">
        <ol className="steps">
          <li><a href={RELEASE}>Download the release</a> and close the game.</li>
          <li>Put the <code>sea</code> folder and <code>sea-patcher.exe</code> next to <code>FL_2027.exe</code>, and <code>sea.dll</code> inside <code>sea</code>.</li>
          <li>Run <code>sea-patcher.exe status</code>. It should say <code>original</code>.</li>
          <li>Run <code>sea-patcher.exe install</code>. It keeps a copy of your exe.</li>
          <li>Start the game. <code>sea/sea.log</code> tells you if Sea is running.</li>
        </ol>
        <p className="note-below">To remove Sea, run <code>sea-patcher.exe uninstall</code> and delete the <code>sea</code> folder.</p>
        <div className="callout warning" role="note">
          <span className="mark" aria-hidden="true" />
          <div>
            <p className="title">Before you start</p>
            <p>Back up your saves: Sea is a preview, and we've barely tested leagues, cups and Master League. Don't use it online.</p>
          </div>
        </div>
      </div>
    </Section>
  )
}
