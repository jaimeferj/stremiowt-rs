// What the panel says about each person, and what the host can do there: not wait for somebody, and pass the role on.
// For the role see docs/FAST.md, section 8. The relay decides, this only shows what the program says. Without `hostName` the relay does
// not know of it. Runs right after inject.js, which hands over what it needs in `W.parts`.
(() => {
  const W = window.__wt, P = W && W.parts;
  if (!P) return;
  const { T, send, make, button } = P;

  const pass = to => send('pass-host', { to });
  const small = b => { b.style.cssText = 'flex: none; width: auto; min-height: 32px; margin-left: auto; padding: 4px 12px; font-size: var(--wt-small);'; return b; };

  // Who the host is, and to whom they can pass that.
  const role = (row, name, s) => {
    if (!s.hostName) return;
    if (name === s.hostName) {
      const crown = make('span', 'wt-row-ic', '👑');
      crown.title = T("L'hôte");
      row.append(crown);
    }
    if (!s.host) return;
    if (s.asked) { if (name === s.asked) row.append(small(button('x', T('Annuler'), '', () => pass('')))); }
    else if (s.canHost.includes(name)) row.append(small(button('crown', T('Rendre hôte'), '', () => pass(name))));
  };

  // Who holds the room up, or may load without holding it up, on a line of its own under the name.
  const waitLine = (row, name, s) => {
    const skipped = (s.notWaited || []).includes(name);
    if (!skipped && !(s.loading || []).includes(name)) return;
    const line = make('div');
    line.style.cssText = 'flex: 1 0 100%; box-sizing: border-box; display: flex; align-items: center; margin: 4px 0 0; padding-left: 38px;';
    // Texts of the original for a list, with blanks in front.
    line.append(make('span', 'wt-hint', T(skipped ? "   ⏩ on ne l'attend pas" : '   ⏳ chargement…').trim()));
    if (s.host && name !== s.name)
      line.append(small(button('users', T(skipped ? "L'attendre" : "Ne plus l'attendre"), '', () => send('wait-for', { who: name, on: skipped }))));
    row.style.flexWrap = 'wrap';
    row.append(line);
  };

  let card = null, shown = '';

  W.host = {
    // One person in the panel's list. `names` has them as they are; what the list shows may be cut.
    row(row, at, s) {
      const name = (s.names || [])[at];
      role(row, name, s);
      if (name) waitLine(row, name, s);
    },

    // What is to be said under that list.
    people(list, s) {
      if (!s.hostName || !s.host) return;
      if (s.asked) list.append(make('div', 'wt-hint', T(s.yes ? "{0} a dit oui : le changement se fait dès que plus rien d'autre n'est en cours." : 'En attente de la réponse de {0}…', s.asked)));
      else if (s.names.some(name => name !== s.hostName && !s.canHost.includes(name)))
        list.append(make('div', 'wt-hint', T("Pour devenir l'hôte, il faut avoir stremiowt-rs, et un nom que personne d'autre n'a ici.")));
    },

    // For whoever is asked, also with the panel closed and a film on. It goes away when the question does.
    card(s) {
      const what = s.asksMe ? JSON.stringify([s.hostName, s.yes]) : '';
      if (what === shown && (!card || document.body.contains(card))) return;
      if (card) card.remove();
      card = null;
      shown = what;
      if (!what) return;
      const style = 'font: 14px/1.4 PlusJakartaSans, "Segoe UI", system-ui, sans-serif; color: #fff;';
      card = make('div');
      card.id = 'wt-host';
      card.style.cssText = style + 'position: fixed; left: 50%; top: 90px; transform: translateX(-50%); z-index: 2147483647; max-width: 360px; padding: 14px 16px; border-radius: 16px; background: rgba(15,13,32,.92); border: 1px solid rgba(255,255,255,.1); overflow-wrap: anywhere;';
      card.append(make('div', null, s.yes ? T("Tu deviens l'hôte dès que plus rien d'autre n'est en cours.") : T("{0} te propose de devenir l'hôte.", s.hostName)));
      const answer = (text, yes, color) => {
        const b = make('button', null, text);
        b.style.cssText = style + 'margin: 10px 10px 0 0; padding: 8px 16px; border-radius: 999px; border: 0; cursor: pointer; background: ' + color + ';';
        b.onclick = e => { e.stopPropagation(); send('answer-host', { yes }); };
        card.append(b);
      };
      if (!s.yes) answer(T('Accepter'), true, '#7b5bf5');
      answer(s.yes ? T('Annuler') : T('Refuser'), false, 'rgba(255,255,255,.14)');
      document.body.appendChild(card);
    },
  };
})();
