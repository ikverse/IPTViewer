// IPTViewer on an LG TV (webOS): the app's start. The joined app itself is the Samsung app's
// samsung/app/start.ts: same brain, same screens. Only the TV's parts differ (lg/platform).
// In a PC browser the PC stand-ins are used, as in the Samsung app.

import { boot } from "../../samsung/app/start";
import { createLgPlatform, isLgTv } from "../platform/index";

boot({ tv: () => (isLgTv() ? createLgPlatform() : null), usbFiles: false });
