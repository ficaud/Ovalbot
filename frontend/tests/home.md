# Home page regression checks

Run against the static build with a signed-in test user and intercepted API requests.

1. Hold the matches response from opening a ticket dialog. Close it, switch
   teams twice, and resolve the middle response first. Loading must remain
   visible. Resolve the last response, then the dialog response: only the last
   selected team's matches should be visible.
