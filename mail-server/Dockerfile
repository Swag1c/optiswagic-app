FROM node:20-alpine
WORKDIR /app
COPY server.cjs ./
ENV NODE_ENV=production
ENV PORT=8787
EXPOSE 8787
USER node
CMD ["node", "server.cjs"]
