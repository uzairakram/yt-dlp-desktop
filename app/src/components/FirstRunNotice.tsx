import { Icon, Logo } from "./Icon";

export function FirstRunNotice({ onAccept }: { onAccept: () => void }) {
  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-labelledby="legal-title">
      <div className="modal legal-modal">
        <div className="legal-brand">
          <Logo size={44} />
          <div>
            <h2 id="legal-title">Welcome to Fetchly</h2>
            <p className="muted">A desktop front end for yt-dlp.</p>
          </div>
        </div>

        <div className="legal-copy">
          <p>
            Fetchly does not host or distribute media. It runs the open-source{" "}
            <strong>yt-dlp</strong> downloader on your computer at your request.
          </p>
          <ul className="icon-list">
            <li>
              <Icon name="shield" />
              <span>
                You are responsible for complying with the terms of service of the sites you use
                and with copyright law in your jurisdiction.
              </span>
            </li>
            <li>
              <Icon name="eye" />
              <span>
                Only download content you have the right to download. Fetchly adds no capability
                to bypass DRM or access controls.
              </span>
            </li>
            <li>
              <Icon name="key" />
              <span>
                Credentials are stored in your operating system's keychain, never in plain-text
                settings.
              </span>
            </li>
            <li>
              <Icon name="info" />
              <span>
                Fetchly is an independent project and is not affiliated with yt-dlp or any video
                platform. yt-dlp is distributed under the Unlicense; ffmpeg is used under the
                LGPL or GPL depending on the build.
              </span>
            </li>
          </ul>
        </div>

        <div className="modal-actions">
          <button className="btn primary" onClick={onAccept} autoFocus>
            <Icon name="check" />
            I understand and accept
          </button>
        </div>
      </div>
    </div>
  );
}
