import { RELEASE } from '@/lib/site'
import { Button } from '../ui/button'
import { Section } from './section'

export function Install() {
  return (
    <Section
      id="install"
      title="Install"
      name="Install"
      animal={['anemone', 150]}
      about={
        <>
          <p>Sea works with one build of <code>FL_2027.exe</code>, the one with 461,007,872 bytes.</p>
          <a href="/docs/install">Full instructions</a>
        </>
      }
    >
      <div className="demo">
        <Button asChild className="mb-8"><a href={RELEASE}>Download</a></Button>
        {/* the same steps as in docs/GUIDE.md */}
        <ol className="steps">
          <li>Close the game. Copy what is in the zip next to <code>FL_2027.exe</code>: the folder <code>sea</code> and <code>sea-patcher.exe</code>.</li>
          <li>Open that folder in File Explorer, click the address bar, type <code>cmd</code> and press Enter.</li>
          <li>Run <code>sea-patcher.exe status</code>. Continue for <code>original</code> or <code>sea-legacy</code>. For <code>sea-installed</code>, skip to step 5. If it says <code>sider-installed</code>, restore the original exe first: Sea does not install over sider.</li>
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
