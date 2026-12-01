package leadwebia

import (
	"crypto/hmac"
	"crypto/sha256"
	"encoding/hex"
	"strings"
)

// SignatureHeader is the header LeadWebia signs webhook deliveries with.
const SignatureHeader = "X-LeadWebia-Signature"

// ComputeSignature returns "sha256=<hex HMAC-SHA256 of the raw body>", as LeadWebia sends it.
func ComputeSignature(rawBody []byte, secret string) string {
	mac := hmac.New(sha256.New, []byte(secret))
	mac.Write(rawBody)
	return "sha256=" + hex.EncodeToString(mac.Sum(nil))
}

// VerifySignature reports whether header (the X-LeadWebia-Signature value)
// matches the raw request body signed with the webhook's signing secret.
// Pass the body exactly as received, before any JSON parsing. The comparison
// is constant-time.
//
//	body, _ := io.ReadAll(r.Body)
//	if !leadwebia.VerifySignature(body, r.Header.Get(leadwebia.SignatureHeader), secret) {
//		http.Error(w, "bad signature", http.StatusUnauthorized)
//		return
//	}
func VerifySignature(rawBody []byte, header, secret string) bool {
	if header == "" || secret == "" {
		return false
	}
	expected := ComputeSignature(rawBody, secret)
	return hmac.Equal([]byte(expected), []byte(strings.TrimSpace(header)))
}
