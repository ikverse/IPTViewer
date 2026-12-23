// IPTViewer on a Samsung TV: the app's start. The joined app itself is app/start.ts, shared
// with the LG TV app (lg/app/main.ts).

import { createTvPlatform, isSamsungTv } from "../platform/tv/index";
import { boot } from "./start";

boot({ tv: () => (isSamsungTv() ? createTvPlatform() : null), usbFiles: true });
