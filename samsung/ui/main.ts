// Start of the screens. `startUi()` is what the joined app (round 3) calls with the real
// brain, player and platform; the dev page calls it with the stand-ins.

import { use } from './services.ts';
import type { Services } from './services.ts';
import { app } from './app.ts';
import { homeScreen } from './screens/home.ts';
import { liveScreen } from './screens/live.ts';
import { libraryScreen } from './screens/library.ts';
import { detailScreen } from './screens/detail.ts';
import { searchScreen } from './screens/search.ts';
import { settingsScreen } from './screens/settings.ts';
import { providersScreen, signinScreen, syncScreen, expiredScreen, accountScreen } from './screens/auth.ts';
import { playerScreen } from './screens/player.ts';
import { diagnosticsScreen } from './screens/diagnostics.ts';

export function startUi(stage: HTMLElement, services: Services, start = 'home', arg?: any) {
  use(services);
  app.init(stage);
  [homeScreen(), liveScreen(), libraryScreen('movie'), libraryScreen('series'), libraryScreen('mylist'), detailScreen(), searchScreen(), settingsScreen(),
    providersScreen(), signinScreen(), accountScreen(), syncScreen(), expiredScreen(), playerScreen(), diagnosticsScreen()].forEach(s => app.register(s));
  app.setProvider('Home');
  app.go(start, start === 'player' ? { id: arg } : arg, true);
}
