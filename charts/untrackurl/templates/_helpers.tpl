{{- define "untrackurl.name" -}}
{{- default .Chart.Name .Values.nameOverride | trunc 63 | trimSuffix "-" }}
{{- end }}

{{- define "untrackurl.fullname" -}}
{{- if .Values.fullnameOverride }}
{{- .Values.fullnameOverride | trunc 63 | trimSuffix "-" }}
{{- else }}
{{- $name := default .Chart.Name .Values.nameOverride }}
{{- if contains $name .Release.Name }}
{{- .Release.Name | trunc 63 | trimSuffix "-" }}
{{- else }}
{{- printf "%s-%s" .Release.Name $name | trunc 63 | trimSuffix "-" }}
{{- end }}
{{- end }}
{{- end }}

{{- define "untrackurl.selectorLabels" -}}
app.kubernetes.io/name: {{ include "untrackurl.name" . }}
app.kubernetes.io/instance: {{ .Release.Name }}
{{- end }}

{{- define "untrackurl.labels" -}}
helm.sh/chart: {{ printf "%s-%s" .Chart.Name .Chart.Version | replace "+" "_" }}
{{ include "untrackurl.selectorLabels" . }}
app.kubernetes.io/version: {{ .Chart.AppVersion | quote }}
app.kubernetes.io/managed-by: {{ .Release.Service }}
{{- end }}

{{- define "untrackurl.vpnSecretName" -}}
{{- default (printf "%s-vpn" (include "untrackurl.fullname" .)) .Values.vpn.existingSecret }}
{{- end }}

{{- define "untrackurl.autheliaMiddleware" -}}
{{- default (printf "%s-authelia" (include "untrackurl.fullname" .)) .Values.authelia.middlewareName }}
{{- end }}
