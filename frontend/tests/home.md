# Home page regression checks

Run against the static build with a signed-in test user and intercepted API requests.

1. Hold the matches response from opening a ticket dialog. Close it, switch
   teams twice, and resolve the middle response first. Loading must remain
   visible. Resolve the last response, then the dialog response: only the last
   selected team's matches should be visible.
2. Return 503 for `/api/requests`: editing should be blocked and Retry visible.
   Retry with `[]` and verify a new request can be entered. A 401 must show a
   sign-in link instead. Failed refreshes must keep known active icons.
3. Change a pending order to accepted without reloading. Open its dialog:
   verify the pack confirmation button, countdown and locked fields. Return
   a failed order on the next open and check Retry. Switch teams while the
   request is loading: no dialog should open for the previous team.
